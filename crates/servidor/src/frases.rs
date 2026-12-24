//! Las frases con que Órbita lleva una conversación hacia la cita. Estas son las de fábrica; el dueño cambia las que
//! quiera desde la pantalla y manda la suya. Varias versiones se separan con un renglón `---`: se usan todas y, con el
//! tiempo, más las que consiguen más respuestas (`aprender.rs`).
//!
//! Las marcas se llenan con datos reales. Una versión que pide un dato que no se sabe no se usa.

use axum::Json;
use axum::extract::State;
use orbita_datos::punto::Punto;
use orbita_datos::frases;
use orbita_datos::sesiones::Rol;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Estado, Fallo, Yo};

/// Clave, cuándo se usa y el texto de fábrica. `[solo texto]` al principio: se manda sin fotos ni ficha.
pub const DE_FABRICA: [(&str, &str, &str); 220] = [
    ("captura_vehiculo", "Escribirle a quien preguntó en Facebook o Marketplace por un carro, desde una captura", "{saludo} {estimado} {nombre}{presentacion}.\n\nMe escribiste {origen} por {el_vehiculo}. Ahí van las fotos y los datos.\n\n¿Qué día lo vienes a ver?"),
    ("captura_conocido", "Preguntó en Facebook o Marketplace y ya le habías mandado ese carro por WhatsApp", "{saludo} {estimado} {nombre}{presentacion}.\n\nVi tu mensaje {origen}, {el_vehiculo} todavía lo tengo.\n\n¿Qué día vienes a verlo?"),
    ("captura_conocido_todos", "Escribió en Facebook o Marketplace, ya conversaron por WhatsApp y no dijo cuál le gusta", "{saludo} {estimado} {nombre}{presentacion}.\n\nVi tu mensaje {origen}. Estos son los carritos que tengo ahora, con su precio.\n\n¿Cuál te interesa?"),
    ("captura_llegaron", "En Facebook o Marketplace le dijiste que te llegaron más", "{saludo} {estimado} {nombre}{presentacion}.\n\nComo te dije {origen}, me llegaron más carritos. Ahí van con su precio.\n\n¿Cuál te interesa?"),
    ("captura_todos", "Lo mismo, si no se sabe cuál le gustó: van todos con su precio", "{saludo} {estimado} {nombre}{presentacion}.\n\nMe escribiste {origen} por los carritos que tengo. Estos son los disponibles, con su precio.\n\n¿Cuál te interesa?"),
    (
        "inicio_vehiculo",
        "Abrir cuando se sabe qué vehículo miraba",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nHace poco hablamos {origen} de {el_vehiculo}. Te mando fotos y la ficha.\n\n¿Lo sigues buscando?\n---\n{saludo} {estimado} {nombre}{presentacion}.\n\nMe acordé de ti por {el_vehiculo}. Ahí van las fotos y la ficha.\n\n¿Lo vienes a ver?\n---\n[solo texto] {saludo} {estimado} {nombre}{presentacion}.\n\nTe escribo por {el_vehiculo} que te interesó. ¿Te paso las fotos y la ficha?",
    ),
    (
        "inicio_opciones",
        "Abrir cuando se sabe qué busca, pero no cuál",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nHace poco hablamos {origen} y te busqué unos carritos. Mira:\n\n¿Cuál te interesa?\n---\n{saludo} {estimado} {nombre}{presentacion}.\n\nTe tengo unos carritos como el que buscabas. Mira:\n\n¿Cuál te gustaría ver primero?",
    ),
    (
        "inicio_ya_no_esta",
        "Se le iba a escribir por un carro que ya no está: se le ofrecen los parecidos",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nYa no tengo {el_vehiculo} que te interesaba, pero tengo estos parecidos:\n\n¿Cuál te interesa?",
    ),
    (
        "inicio_cambio",
        "Abrir cuando daría algo en parte de pago",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nLo que tienes para dar en parte de pago sí te lo recibo. ¿Qué carrito buscas?",
    ),
    (
        "inicio_economico",
        "Abrir cuando busca algo económico, sin decir cuánto",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nHablamos {origen} de que buscas un carrito económico.\n\n¿Hasta cuánto tienes pensado?\n---\n{saludo} {estimado} {nombre}{presentacion}.\n\nTe escribo para ayudarte con un carrito económico.\n\n¿Hasta cuánto tienes pensado?",
    ),
    (
        "inicio_no_hay",
        "Abrir cuando busca un modelo que no hay",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nTe escribo por el {modelo}. Por ahora no tengo, pero te muestro algo parecido.\n\n¿Hasta cuánto tienes pensado?",
    ),
    (
        "inicio_nada",
        "Abrir cuando no se sabe qué busca",
        "{saludo} {estimado} {nombre}{presentacion}.\n\nVi {origen} que andas buscando un carrito. ¿Qué modelo tienes en mente?\n---\n{saludo} {estimado} {nombre}{presentacion}.\n\nTe escribo por los carritos que tengo. ¿Qué andas buscando?",
    ),
    (
        "inicio_retomar",
        "Volver a escribirle a quien ya conversó",
        "{saludo} {estimado} {nombre}. ¿Cómo has estado?\n\nMe acordé de ti por {el_vehiculo}. ¿Lo sigues buscando?\n---\n{saludo} {estimado} {nombre}. ¿Cómo has estado?\n\n¿Pudiste conseguir el carrito que buscabas o seguimos viendo?",
    ),
    (
        "vuelve_a_saludar",
        "Alguien con quien ya se habló vuelve a decir «hola»",
        "{saludo}. ¿Sigues viendo {el_vehiculo}?\n---\n{saludo}. ¿En qué te ayudo?\n---\n{saludo}. ¿Qué carrito te gustaría ver?",
    ),
    ("si_quiere_venir", "Dijo que sí a venir", "Qué bueno. ¿Qué día te queda mejor, {dia_a} o {dia_b}?"),
    (
        "si_le_interesa",
        "Dijo que sigue interesado",
        "Qué bueno. Lo mejor es que lo veas y lo pruebes. ¿Te queda {dia_a} o {dia_b}?\n---\nVen sin compromiso, lo ves y lo probamos. ¿Te queda bien {dia_a}?",
    ),
    ("listo_para_comprar", "Se le notan muchas ganas y falta poner el día", "Te lo muestro {dia_a}. ¿A qué hora vienes?\n---\n¿Vienes {dia_a} o te queda mejor {dia_b}?"),
    ("vende_el_suyo", "Quiere vender su vehículo, o pregunta cuánto se cobra por venderlo", "Te ayudo a venderlo aquí en el patio, y si buscas otro te lo recibo en parte de pago.\n\nMándame fotos, el año, el kilometraje y en cuánto lo quieres dejar."),
    ("tiene_uno", "Cuenta que tiene un vehículo y no dice para qué", "Qué bueno. ¿Lo das en parte de pago o te ayudo a venderlo?"),
    ("datos_del_suyo", "Mandó la placa, el año o el kilometraje de lo suyo: cuánto vale lo dices tú", "Listo{trato}, ya lo reviso y te confirmo por aquí."),
    ("fotos_del_suyo", "Mandó fotos del vehículo que quiere vender o cambiar", "Listo, ya recibí las fotos. ¿De qué año es y en cuánto lo quieres dejar?"),
    ("entre_varios", "Señala dos o tres y duda entre ellos. {datos}: cada uno con su precio y lo que debe", "Buena elección, los tengo.\n\n{datos}\n\nLos precios son negociables, te ayudo con un descuento.\n\n¿Vienes a verlos {dia_a}? Atiendo hasta las {cierra}."),
    ("cuanto_presupuesta", "Le interesa un vehículo y no ha dicho cuánto tiene", "¿Cuánto tienes pensado invertir? Así te ayudo con el precio.\n---\n¿Cuánto estás presupuestando? Así te ayudo con un descuentito."),
    ("presupuesto_cerca", "Dijo cuánto tiene y está cerca del precio de ese vehículo", "Con eso conversamos{trato}, {el_vehiculo} es negociable.\n\n¿Qué día vienes a verlo?\n---\nPor {el_vehiculo} llegamos a un acuerdo aquí en el patio{trato}.\n\n¿Qué día vienes a verlo?"),
    ("que_necesita", "Todavía no se sabe si busca en serio", "¿Lo necesitas para ya o estás viendo con calma?\n---\n¿Para qué necesitas el carrito? Así te digo cuál te conviene."),
    ("no_le_interesa", "Dijo que no a ese vehículo", "Sin problema. ¿Buscas algo distinto? Dime qué necesitas y te digo qué carritos tengo."),
    ("falta_hora", "Puso el día y falta la hora", "Listo. ¿A qué hora te queda bien {dia}? Atiendo de {abre} a {cierra}."),
    ("te_espero_ese_dia", "Puso el día y no la hora, y Órbita confirma las visitas: queda anotado", "Perfecto{trato}, te espero {dia}. Atiendo de {abre} a {cierra}."),
    ("hoy_ya_cierra", "Quiere venir hoy y ya no alcanza a llegar", "Por hoy ya estoy cerrando{trato}. ¿Te queda bien {dia_a} desde las {abre}?"),
    ("falta_dia", "Puso la hora y falta el día", "¿Qué día sería, {dia_a} o {dia_b}?"),
    ("aun_no_abre", "Dice que ya viene y todavía no es hora", "Atiendo desde las {abre}{trato}, aquí te espero."),
    ("fuera_de_visitas", "Pidió una hora en que no se atiende", "A esa hora ya no alcanzo, atiendo de {abre} a {cierra}. ¿Te queda bien {dia} a las {cerca}?"),
    ("dia_cerrado", "Pidió un día en que no se atiende", "Ese día no atiendo. ¿Te queda bien {dia_a} o {dia_b}?"),
    ("cita_abierta", "Dice dos días posibles para venir. {dias}: los que dijo", "Sin problema{trato}.\n\n{dias} te espero y te atiendo yo."),
    ("cita_anotada", "Puso día y hora, y falta que una persona confirme", "Perfecto. Te anoto para {dia} a las {hora}. Te confirmo."),
    ("cita_confirmada", "La visita queda confirmada", "Listo, {nombre}. Te espero {dia} a las {hora}. Al llegar pregunta por {asesor}."),
    ("cita_vispera", "La noche anterior a la visita. {a_las}: la hora, si quedaron en una", "{saludo} {estimado} {nombre}. Te espero mañana{a_las} acá en el patio.\n\nAl llegar pregunta por mí, {asesor}, así queda válido el descuento que quedamos."),
    ("reagendar", "No pudo venir el día que quedaron", "No te preocupes{trato}, ¿qué día te queda bien? Con gusto te espero."),
    ("si_vino", "Cuenta que sí vino al patio", "Qué bueno{trato}, ¿qué te pareció y quién te atendió?"),
    ("cita_recordatorio", "El mismo día, unas horas antes de la visita", "{saludo} {estimado} {nombre}. Te espero {dia} a las {hora} para que veas {el_vehiculo}.\n\n¿Todo en pie?"),
    ("cita_recordatorio_dia", "La mañana de la visita, si dijo el día y no la hora", "{saludo} {estimado} {nombre}. Hoy tengo todo listo para que veas {el_vehiculo}.\n\n¿A qué hora te queda bien?"),
    ("cita_recordatorio_dos", "La mañana del primer día, si dijo dos. {dias}: los que dijo", "{saludo} {estimado} {nombre}. Te espero {dias} para que veas {el_vehiculo}.\n\n¿Qué día te queda mejor?"),
    ("cita_paso", "La noche del día de la visita, si nadie anotó si vino. {dia}: hoy, o el día que era", "{saludo} {estimado} {nombre}, disculpa que te escriba a esta hora.\n\n¿Pudiste venir {dia} al patio?\n\nSi no alcanzaste no hay problema, dime qué día te espero."),
    ("cita_no_vino", "No llegó a la visita", "{saludo} {estimado} {nombre}. Te estuve esperando. ¿Te queda bien otro día?"),
    ("cita_despues", "Vino a ver y no se ha decidido", "{saludo} {estimado} {nombre}. ¿Qué te pareció {el_vehiculo}?\n---\n{saludo} {estimado} {nombre}. ¿Qué te parecieron los carritos que viste?"),
    (
        "listo_y_callado",
        "Se le notaban ganas y dejó de escribir",
        "¿Te quedó alguna duda con {el_vehiculo}?\n---\nTe muestro {el_vehiculo} {dia_a}. ¿Te queda bien?\n---\n¿Pudiste revisar lo que te mandé?",
    ),
    (
        "otro_parecido",
        "Segundo seguimiento: se le muestra otro que le puede servir",
        "Mira, también tengo {el_vehiculo}, por si te sirve más.\n\n¿Te paso los detalles?\n---\nMira, {el_vehiculo} también te puede servir.\n\n¿Qué te parece?",
    ),
    (
        "llego",
        "Llegó un vehículo que buscaba",
        "{saludo}, {nombre}. Me llegó {el_vehiculo} y me acordé de ti.\n\n¿Te paso las fotos?\n---\n{saludo}, {nombre}. ¿Todavía buscas un carrito? Me acaba de llegar {el_vehiculo}.",
    ),
    (
        "novedades",
        "Llegaron dos o más carros que todavía no ha visto",
        "{saludo} {estimado} {nombre}. Mira, me llegaron estos carritos:\n\n¿Cuál te interesa?\n---\n{saludo} {estimado} {nombre}. Te actualizo, estos carritos me acaban de llegar:\n\n¿Te gusta alguno para que vengas a verlo?",
    ),
    (
        "apertura_sin_respuesta",
        "Le escribimos primero y no contestó: una sola vez más",
        "{saludo} {estimado} {nombre}. ¿Alcanzaste a ver lo que te mandé?\n---\n{saludo} {estimado} {nombre}. Si buscas otro carrito, dime cuál y te digo si lo tengo.",
    ),
    ("no_lo_tengo", "Pide un modelo que no hay", "{modelo} no me queda ninguno por ahora{trato}, apenas me llegue uno te aviso.\n---\nPor ahora no tengo {modelo}{trato}, apenas me llegue uno te escribo."),
    ("te_aviso", "Insiste en un modelo que ya se le dijo que no hay. Cuando llegue uno, Órbita le escribe", "Ya{trato}, apenas me llegue un {modelo} te escribo.\n---\nListo{trato}, te aviso apenas tenga un {modelo}."),
    ("que_te_aviso", "Pide que le avises cuando llegue uno, y no se sabe cuál", "¿Qué modelo buscas{trato}? Apenas me llegue uno te aviso."),
    ("ya_no_esta", "Pregunta por uno que se le había ofrecido y ya no está", "{modelo} ya está reservado{trato}."),
    ("que_presupuesto", "Para buscarle uno parecido al que pidió", "¿Hasta cuánto tienes pensado? Te digo qué tengo parecido."),
    ("con_ubicacion", "Después de decirle dónde queda", "¿Qué día te queda bien para pasar?"),
    ("con_ubicacion_cerrado", "Lo mismo, si hoy no se atiende", "Hoy no atendemos, te espero {dia_a} o {dia_b}. ¿Qué día te queda bien?"),
    ("direccion", "La dirección exacta: va una sola vez, cuando la piden o al quedar la cita. Vacía: se usan las respuestas de «ubicación»", ""),
    ("mapa", "El punto en el mapa que acompaña a la dirección: «latitud, longitud» o el enlace largo de Google Maps", ""),
    ("pregunta_por_mi", "Con la dirección y al quedar la cita: que pregunte por ti. Hasta dos veces por conversación", "Cuando llegues pregunta por {asesor}."),
    ("traspaso_aparte", "Solo si pregunta por la notaría o cuánto cuesta el traspaso. Vacía: lo contesta una persona", ""),
    ("con_papeles", "Después de contestar por los papeles o el traspaso", "Atiendo de {abre} a {cierra}. ¿Me visitas {dia_a}?"),
    ("con_catalogo", "Acompaña siempre al catálogo: solo, casi nadie lo contesta", "Te paso todos los carritos que tengo. ¿Cuál te interesa?"),
    ("ya_vio_todo", "Ya tiene las fotos de todos y sigue interesado", "¿Qué modelo buscas o hasta cuánto tienes pensado? Así te digo cuál te conviene."),
    ("quien_soy", "Pregunta quién le escribe o de dónde salió su número", "Soy {asesor} de {negocio}. Me escribiste hace unos días por los carritos que tengo.\n\n¿Todavía buscas uno?"),
    ("economico_hasta", "Hasta qué precio se considera económico. Solo el número", "5000"),
    ("los_economicos", "Busca algo económico y no dice cuánto: van las fotos de todos los de ese precio para abajo", "Estos son los carritos económicos que tengo, de ${tope} para abajo:\n\n¿Cuánto tienes pensado? Así te ayudo a escoger."),
    ("los_mas_baratos", "Pregunta cuál es el más barato", "Estos son los más económicos que tengo:\n\n¿Cuál vienes a ver?"),
    ("mas_baratos", "Mira uno y pide algo más barato: van los que cuestan menos", "Sí, más económicos tengo estos:\n\n¿Cuál te interesa?"),
    ("no_hay_mas_barato", "Pide algo más barato y el que mira ya es de los más económicos", "Ese es de los más económicos que tengo{trato}.\n\n¿Cuánto tienes pensado? Así te ayudo con el precio."),
    ("le_parece_caro", "Dice que está caro o que no le alcanza", "No te preocupes{trato}, el precio es negociable.\n\n¿Cuánto tienes pensado? Así te ayudo."),
    ("parecidos", "Pide otros parecidos al que mira: van con foto y precio", "Mira, estos son parecidos:\n\n¿Cuál te interesa?"),
    ("es_patio", "Pregunta si eres el dueño o es un patio, o por qué se vende", "Es patio de compra y venta{trato}, aquí tengo los papeles y todo.\n\n¿Lo vienes a ver?"),
    ("llega_tarde", "Quedó en venir hoy y avisa que se atrasa", "No te preocupes{trato}, aquí te espero. Atiendo hasta las {cierra}."),
    ("sigue_aqui", "Quedó en venir y pregunta si todavía lo tienes", "Sí{trato}, aquí lo tengo. Te espero {dia}."),
    ("es_de_fiar", "Pregunta si es de confianza", "No te preocupes{trato}, es patio de compra y venta y aquí tengo los papeles.\n\nVen con tu mecánico y lo probamos, sin compromiso."),
    ("precio_real", "Pregunta si el precio del anuncio es real", "Sí{trato}, ese es el precio y es negociable.\n\n¿Lo vienes a ver?"),
    ("oferta_y_viene", "Ofrece casi lo que cuesta y dice qué día viene: va antes de confirmarle el día", "Con eso conversamos{trato}, aquí viéndolo lo cerramos."),
    ("oferta_baja_y_viene", "Lo mismo, si ofrece menos", "Súbele un poquito{trato} y hacemos negocio, aquí viéndolo lo conversamos."),
    ("cual_recomiendo", "Pregunta cuál le recomiendas entre los que vio. {datos}: cada uno con su precio y lo que debe", "Depende para qué lo necesitas{trato}:\n\n{datos}\n\nVen a verlos {dia_a} y los probamos, sin compromiso."),
    ("que_recomiendo", "Pide consejo y no ha visto ninguno", "Depende para qué lo necesitas{trato}. ¿Hasta cuánto tienes pensado? Así te digo cuál te queda mejor."),
    ("para_que", "Cuenta para quién o para qué lo quiere, y no ha dicho cuánto tiene", "Con gusto te ayudo a escoger{trato}. ¿Hasta cuánto tienes pensado?"),
    ("para_alguien", "Cuenta para quién es el que está mirando", "Qué bueno{trato}. Ven a verlo y lo prueban con calma, sin compromiso.\n\n¿Qué día te queda bien?"),
    ("video", "Pide un video: lo grabas tú. {cuando}: ahorita, o mañana temprano", "Listo{trato}, {cuando} te lo grabo y te lo mando por aquí.\n\nMientras, ahí van las fotos:"),
    ("matricula_aparte", "Pregunta quién paga lo que debe. {matricula}: lo que dice su ficha", "{matricula}{trato}."),
    ("matricula_al_dia", "Lo mismo, si no debe nada", "No debe nada{trato}, está al día."),
    ("este_numero", "Pregunta a qué número llamarte", "A este mismo número{trato}, por aquí te atiendo."),
    ("te_llamo", "Pide que lo llames: Órbita te avisa enseguida. {cuando}: en un momento, o mañana temprano", "Claro{trato}, {cuando} te llamo."),
    ("lo_consulta", "Lo va a conversar con alguien", "Claro{trato}, convérsalo con calma.\n\nSi quieren, vengan juntos a verlo, sin compromiso."),
    ("vio_los_carritos", "Seguimiento a quien ya vio el catálogo y no dijo cuál le gusta", "¿Te gustó alguno de los carritos que te pasé? Dime cuál y te cuento más.\n---\n¿Pudiste ver los carritos que te pasé? Dime cuál te gustó y te ayudo con el precio."),
    ("sigue_buscando", "Seguimiento a quien no se sabe qué busca", "¿Sigues buscando un carrito? Cuéntame qué necesitas y te digo qué tengo.\n---\n¿Todavía buscas un carrito? Dime hasta cuánto tienes pensado y te paso los que mejor te queden."),
    ("los_mas_nuevos", "Pregunta cuál es el más nuevo", "Estos son los más nuevos que tengo:\n\n¿Cuál te interesa?"),
    ("estaba_cerrado", "Vino y encontró cerrado", "Disculpa{trato}, qué pena. Atiendo de {abre} a {cierra}.\n\n¿Qué día vienes? Me avisas y te espero yo."),
    ("equivocado", "Dice que es un número equivocado: una vez, y no se le escribe más", "Disculpa la molestia{trato}, que tengas buen día."),
    ("son_usados", "Pregunta si son nuevos o usados", "Son usados{trato}, y los revisas con tu mecánico con toda confianza."),
    ("cual_dices", "Dice «el segundo» o «ese» y no se sabe cuál", "¿Cuál{trato}? Dime el modelo o mándame la foto del que te gusta."),
    ("de_cual_dato", "Pregunta un dato y no se sabe de cuál de los que vio", "¿De cuál{trato}? Dime el modelo y te confirmo ese dato."),
    ("tasarlo_aqui", "Pregunta cuánto le das por su carro o su moto", "Eso te lo digo viéndolo aquí en el patio{trato}, sin compromiso.\n\n¿Qué día lo traes?"),
    ("recomiendo_nuevos", "Pide consejo y vio más de tres. {datos}: los dos más nuevos", "De esos, los más nuevos son:\n\n{datos}\n\nVen a verlos {dia_a} y los probamos, sin compromiso."),
    ("ya_llego", "Dice que ya está afuera del patio", "Ya{trato}, pasa y pregunta por mí, {asesor}."),
    ("atiendo_esos_dias", "Pregunta si atiendes el fin de semana, o varios días", "Sí{trato}, {dias} atiendo de {abre} a {cierra}.\n\n¿Qué día te espero?"),
    ("atiendo_ese_dia", "Pregunta si atiendes un día", "Sí{trato}, atiendo de {abre} a {cierra}.\n\n¿Te espero {dias}?"),
    ("pago_lo_veo", "Pide una cuenta o dice que ya pagó: lo ves tú. Órbita nunca da cuentas ni confirma pagos", "Un momento{trato}, eso te lo confirmo yo mismo."),
    ("se_lo_lleva", "Se decidió por uno", "Excelente{trato}. Ven {dia_a} y lo dejamos listo, aquí tengo los papeles.\n\nPregunta por mí, {asesor}."),
    ("se_lo_lleva_ese_dia", "Se decidió, y ya dijo qué día viene", "Excelente{trato}, aquí lo dejamos listo con los papeles."),
    ("se_puede_probar", "Pregunta si lo puede probar", "Claro{trato}, lo probamos aquí en el patio.\n\n¿Qué día te queda bien?"),
    ("ya_vino", "Cuenta que ya fue a verlo", "Qué bueno que viniste{trato}. ¿Qué te pareció?"),
    ("le_hallo_algo", "Él o su mecánico le hallaron un detalle", "Entiendo{trato}, eso lo conversamos en el precio.\n\n¿Qué día vienes y lo cerramos?"),
    ("disculpa_demora", "Reclama que nadie le contesta", "Disculpa la demora{trato}, aquí estoy. ¿En qué te ayudo?"),
    ("cerrado", "Quiere venir un día que pusiste que no se atiende. {motivo}: lo que escribiste", "Mil disculpas{trato}, {dia} no atendemos.\n\n{motivo}\n\nTe espero {dia_a} o {dia_b}, de {abre} a {cierra}. ¿Qué día te queda bien?"),
    ("cerrado_aviso", "Tenía visita y ese día no se va a atender: se le avisa enseguida", "{saludo} {estimado} {nombre}, mil disculpas, {dia} no vamos a poder atenderte.\n\n{motivo}\n\nTe espero {dia_a} o {dia_b}, de {abre} a {cierra}. ¿Qué día te queda bien?"),
    ("recien_reservado", "Le hablabas de un carro y en ese momento dejó de estar disponible", "Sabes que{trato}, mil disculpas, {el_vehiculo} lo acaban de reservar.\n---\nMil disculpas{trato}, {el_vehiculo} lo acaban de reservar hace un momento."),
    ("recien_vendido", "Lo mismo, si marcaste que de ese carro se puede decir que se vendió", "Sabes que{trato}, mil disculpas, {el_vehiculo} lo acaban de negociar, ya se vendió.\n---\nMil disculpas{trato}, {el_vehiculo} lo acaban de negociar hace un momento, ya se vendió."),
    ("ya_salio_reservado", "Sigue hablando de un carro que ya hace días que no está", "Mil disculpas{trato}, {el_vehiculo} ya está reservado."),
    ("ya_salio_vendido", "Lo mismo, si marcaste que de ese carro se puede decir que se vendió", "Mil disculpas{trato}, {el_vehiculo} ya se vendió."),
    ("aviso_reservado", "Venía por un carro o esperaba un dato, y ya no está: se le avisa", "{saludo} {estimado} {nombre}, mil disculpas, {el_vehiculo} lo acaban de reservar."),
    ("aviso_vendido", "Lo mismo, si marcaste que de ese carro se puede decir que se vendió", "{saludo} {estimado} {nombre}, mil disculpas, {el_vehiculo} lo acaban de negociar, ya se vendió."),
    ("salio_parecidos", "Después de decirle que ese ya no está: van las fotos con precio de otros", "Tengo estos parecidos:\n\n¿Te gustaría venir a verlos?"),
    ("salio_un_parecido", "Lo mismo, si solo hay uno parecido", "Tengo este otro parecido:\n\n¿Te gustaría venir a verlo?"),
    ("salio_sin_parecidos", "Lo mismo, si no hay ninguno parecido", "¿Qué otro carrito te gustaría ver?"),
    ("los_al_dia", "Pregunta cuáles no deben nada", "Estos están al día, sin valores pendientes:\n\n¿Cuál te interesa?"),
    ("los_de_ese_color", "Nombra un color y hay varios", "De ese color tengo estos:\n\n¿Cuál es el que te gusta?"),
    ("patio_info", "Lo atendiste en el patio y lo escribiste: le pasa lo del vehículo que nombraste", "Ya te paso la información {de_eso}{trato} {nombre}."),
    ("patio_saludo_info", "Marcaste que lo atendiste en el patio, y se sabe qué vehículo quiere", "Un gusto saludarte hoy en el patio{trato} {nombre}, ya te paso la información {de_eso}."),
    ("patio_cual", "Lo atendiste en el patio y no se sabe qué vehículo le gustó", "Cuéntame{trato} {nombre}, ¿cuál de los carritos que viste te gustó más?"),
    ("patio_saludo", "Marcaste que lo atendiste en el patio y no se sabe qué vehículo le gustó", "Un gusto saludarte hoy en el patio{trato} {nombre}.\n\n¿Cuál de los carritos que viste te gustó más?"),
    ("dato_llego", "Contestaste lo que un cliente preguntó: así se lo dice Órbita. {dato}: lo que escribiste", "Ya te confirmo{trato}, {dato}."),
    ("nos_recuerda", "Te recuerda algo que le contaste del carro («me dijo que tenía una fuga»): se te pregunta a ti", "Tienes razón{trato}, disculpa. Eso te lo confirmo bien y te aviso."),
    ("estado_sabido", "Pregunta cómo está un carro y tú ya contaste cómo está. {dato}: lo que dijiste", "{dato}.\n\nVen a revisarlo con calma, si gustas con tu mecánico."),
    ("nos_corrige", "El cliente dice lo contrario de lo que dice el catálogo: se te pregunta a ti", "Déjame confirmarte bien ese dato{trato} y te aviso."),
    ("dato_confirmo", "Pregunta algo del vehículo que el catálogo no trae: se le dice esto, te lo pregunta a ti y se lo contesta", "Ese dato te lo confirmo enseguida."),
    ("si_es_negociable", "Pregunta si el precio es negociable", "Sí, es negociable. Te ayudo con el precio."),
    ("horario", "Pregunta a qué hora se atiende, si se atiende todos los días", "Atiendo todos los días de {abre} a {cierra}."),
    ("sin_credito", "Pregunta por financiamiento. Vacía: se usan las respuestas de «crédito»", ""),
    ("invita_uno", "Cierra una respuesta con datos: lo invita una vez y espera a que escriba", "Te ayudo con un descuento, ven a verlo {dia_a}.\n---\nVen a verlo {dia_a} sin compromiso, lo probamos y te ayudo con el precio."),
    ("invita_varios", "Lo mismo, si se le mostraron varios", "Te ayudo con un descuento, ven a verlos {dia_a}.\n---\nVen a verlos {dia_a} sin compromiso, los probamos y te ayudo con el precio."),
    ("te_espero", "Aceptó venir el día que se le propuso", "Perfecto{trato}, te espero {dia}."),
    ("visita_vaga", "Dice que viene en estos días, sin decir cuál", "Con gusto{trato}, aquí te espero. Me avisas qué día vienes y te respeto el precio."),
    ("tengo_estos", "Nombra un modelo y hay dos o tres: van sus fotos con precio", "Sí, tengo estos:\n\n¿Cuál te gusta más?"),
    ("ultimo_precio", "Pregunta cuánto sería lo último o pide rebaja", "El precio lo conversamos viéndolo{trato}, ahí te doy la manito.\n\nVen {dia} y pregunta por mí, {asesor}."),
    ("ultimo_precio_con_cita", "Lo mismo, si ya quedó en venir", "El precio lo conversamos cuando vengas{trato}.\n\nTe espero {dia} en el patio, pregunta por mí."),
    ("ultimo_insiste", "Vuelve a pedir rebaja. {rebaja}: lo que autorizaste", "En el patio te ayudo con unos {rebaja} menos. Ven {dia} y lo cerramos."),
    ("oferta", "Ofrece un precio", "Súbele un poquito{trato} y hacemos negocio.\n\n¿Qué día vienes? Voy viendo que me lo aprueben.\n---\nAnímate{trato}, súbele un poquito y hacemos negocio.\n\nVen {dia} acá al patio y lo cerramos."),
    ("rebaja_hasta", "Cuántos dólares de rebaja se le mencionan a quien insiste, siempre viniendo al patio. Solo el número, y nunca más de la décima parte del precio. Vacía: no se menciona ninguno", ""),
    ("oferta_buena", "Ofrece casi lo que cuesta", "Ya{trato}, ven {dia} y lo cerramos.\n\nPregunta por mí, {asesor}."),
    ("oferta_baja", "Ofrece mucho menos de lo que cuesta", "Así me queda bajo{trato}, súbele un poquito y conversamos.\n\nVen {dia} a verlo."),
    ("no_puede_ese_dia", "Se le propuso un día y no puede: «mañana trabajo», «¿cómo hacemos?»", "No hay problema{trato}, ven un ratito en la tarde, atiendo hasta las {cierra}.\n\nSi no alcanzas, dime qué día puedes y con gusto te espero.\n---\nTranquilo{trato}, dime qué día puedes y con gusto te espero."),
    ("por_ahora_no", "Le interesa, pero por el momento no puede comprar: se le deja tranquilo y se le vuelve a escribir a las dos semanas", "Listo{trato}, no hay problema. Cualquier cosa me escribes por aquí.\n---\nNo te preocupes{trato}, cuando puedas me escribes y con gusto te ayudo."),
    ("cuenta_para_pagos", "La cuenta donde te pagan: así, tal cual, se la manda Órbita a quien quiere reservar o pagar. Vacía: no pasa ninguna y te avisa", ""),
    ("reserva_porcentaje", "Con cuánto se reserva: qué porcentaje del precio. Solo el número. Vacía: no dice ningún valor y te lo pregunta", ""),
    ("reserva_minimo", "Lo mínimo para reservar, en dólares. Solo el número", ""),
    ("reserva_tope", "Lo máximo que se pide para reservar, en dólares. Solo el número", ""),
    ("reserva_politica", "Qué pasa con el abono si el cliente se arrepiente. Se le dice al pasarle la cuenta, antes de que deposite. Vacía: te lo pregunta", ""),
    ("papeles_valor", "Cuánto cuesta el traspaso cuando no va incluido, en dólares. Solo el número", ""),
    ("reserva_con", "Pregunta con cuánto se reserva", "Con {monto} te lo reservo{trato}.\n\n¿Te paso la cuenta?"),
    ("reserva_cuenta", "Quiere reservarlo: cuánto es y la cuenta", "Claro que sí{trato}, con {monto} te lo reservo. Esta es la cuenta:\n\n{cuenta}\n\nMe mandas la foto del comprobante por aquí para registrarlo."),
    ("pago_cuenta", "Quiere pagar o abonar: la cuenta", "Claro que sí{trato}, esta es la cuenta:\n\n{cuenta}\n\nMe mandas la foto del comprobante por aquí para registrarlo."),
    ("pago_cuenta_monto", "Lo mismo, y ya dijo cuánto va a depositar", "Claro que sí{trato}, los {monto} los puedes depositar aquí:\n\n{cuenta}\n\nMe mandas la foto del comprobante por aquí para registrarlo."),
    ("pago_quedaria", "Sigue a la cuenta, si ya había abonado: cuánto le quedaría", "Con eso te faltarían {saldo}."),
    ("pago_manda_comprobante", "Dice que ya pagó y no mandó la foto", "Perfecto{trato}, mándame la foto del comprobante por aquí para registrarlo."),
    ("pago_comprobante", "Mandó el comprobante: se registra y se te avisa. Aquí nunca se le dice que el pago está confirmado: eso lo dices tú", "Gracias{trato}, ya lo registré. Lo reviso y te confirmo por aquí."),
    ("pago_confirmado", "Dijiste que su pago sí llegó", "Ya me llegaron los {monto}{trato}, gracias."),
    ("pago_falta", "Sigue a la de arriba, si todavía debe", "Te faltan {saldo}."),
    ("pago_rechazado", "Dijiste que su comprobante no sirve", "Revisé el comprobante{trato} y el pago todavía no me aparece. ¿Me lo mandas otra vez?"),
    ("pago_revisando", "Pregunta si ya te llegó su pago y todavía no me lo has dicho", "Todavía lo estoy revisando{trato}. Apenas me aparezca te confirmo por aquí."),
    ("pago_saldo", "Pregunta cuánto le falta", "Te faltan {saldo}{trato}{lleva}."),
    ("pago_se_lo_lleva", "Se lo quiere llevar y todavía debe", "Te faltan {saldo}{trato}. Apenas lo completes te lo llevas{con}."),
    ("pago_todo_listo", "Ya pagó todo y los papeles están listos", "Ya está todo pagado{trato}. Firmamos el contrato de la compra y te lo llevas ese mismo rato con los papeles. Atiendo de {abre} a {cierra}."),
    ("pago_faltan_papeles", "Ya pagó el vehículo y faltan los papeles. {valor}: cuánto cuestan, si lo pusiste", "El vehículo ya está pagado{trato}. Faltan los papeles{valor}."),
    ("pago_papeles_incluidos", "Pregunta cuánto son los papeles y en su trato van incluidos en el precio", "Los papeles ya van incluidos en el precio{trato}, no pagas nada aparte."),
    ("pago_de_cual", "Quiere reservar o pagar y no se sabe cuál", "Con gusto{trato}. ¿Para cuál de los carritos es?"),
    ("matricula_del_suyo", "Mandó la foto de la matrícula del vehículo que quiere vender o cambiar: te aviso para que le digas cuánto debe", "Ya me llegó la matrícula{trato}. La reviso y te confirmo cuánto debe."),
    ("deuda_del_suyo", "Quiere que revises cuánto debe el suyo", "Con gusto{trato}, lo reviso y te confirmo cuánto debe."),
    ("pago_de_que", "Mandó una imagen y no tiene nada reservado: no se adivina", "Me llegó la imagen{trato}. ¿De qué es?"),
    ("trato_en_arreglo", "Se lo quiere llevar, o pediste que se le diga, y todavía lo están arreglando", "Todavía no está listo{trato}, aún lo están arreglando. Apenas esté te aviso por aquí para que vengas.\n---\nSigue en arreglo{trato}. No vengas todavía, yo te escribo cuando quede para que lo retires."),
    ("trato_ya_listo", "Dijiste que ya está listo: se le avisa", "Ya está listo{trato}, puedes venir a retirarlo.\n\n¿Qué día vienes?"),
    ("trato_suelto", "Ya no lo quiere y no había dado nada: el carro queda libre", "Listo{trato}, no hay problema. Cualquier cosa me escribes por aquí."),
    ("cedula_recibida", "Mandó su cédula para el contrato", "Gracias{trato}, ya la tengo para el contrato."),
    ("reservar", "Quiere que se lo aparten. Con cuánto y cómo lo dices tú, y Órbita lo recuerda", "Con una reserva te lo aparto{trato}.\n\n¿Qué día vienes a verlo?"),
    ("reservar_con_cita", "Lo mismo, si ya quedó en venir", "Con una reserva te lo aparto hasta {dia}{trato}."),
    ("ofrece_reserva", "Quedó en venir en varios días y el carro se puede ir antes: solo si se le notan muchas ganas, es de los que vuelan o viene de lejos", "Si quieres asegurarlo, con una reserva te aparto el carrito."),
    ("se_venden_rapido", "Los modelos que se van rápido, separados por comas. A quien viene en varios días por uno de esos se le ofrece reservarlo", ""),
    ("foto_ajena", "Mandó la foto de uno que no es de los tuyos", "Ese no lo tengo{trato}, pero tengo otros carritos.\n\n¿Qué modelo buscas o hasta cuánto tienes pensado?"),
    ("foto_ajena_parecidos", "Lo mismo, y hay de ese modelo", "Ese no lo tengo{trato}, pero tengo estos:\n\n¿Cuál te gusta más?"),
    ("como_quedamos", "Quedó en que hablaban otro día («la otra semana») y ya llegó ese día", "{saludo} {estimado} {nombre}. Quedamos en hablar estos días.\n\n¿Qué día te espero para que veas {el_vehiculo}?\n---\n{saludo} {estimado} {nombre}. ¿Cómo te ha ido?\n\n¿Qué día de estos te espero en el patio?"),
    ("volvio", "Volvió a estar disponible uno por el que preguntó", "{saludo} {estimado} {nombre}. ¿Te acuerdas de {el_vehiculo}? Ya está disponible otra vez.\n\n¿Te paso las fotos?"),
    ("aclara", "No entiende por qué se le escribe", "Disculpa{trato}, te escribo por los carritos que tengo en venta.\n\n¿Buscas alguno en especial?"),
    ("otro_tema", "Pregunta por algo que no es del negocio", "Disculpa{trato}, yo te ayudo con los carritos que tengo en venta."),
    ("quiza_direccion", "Parece que pregunta dónde queda, y no es seguro", "¿Necesitas la dirección{trato}? Te la paso enseguida."),
    ("quiza_fotos", "Parece que quiere fotos, y no es seguro", "¿Te paso las fotos{trato}?"),
    ("quiza_cual", "Parece que pregunta por un vehículo, y no se sabe cuál", "¿De cuál me preguntas{trato}? Dime el modelo y te paso los datos."),
    ("quiza_todo", "Parece que busca uno, y no es seguro", "¿Te paso los carritos que tengo con su precio{trato}?"),
    ("quiza_venir", "Parece que quiere venir, y no es seguro", "¿Vienes a verlo{trato}? Atiendo de {abre} a {cierra}."),
    ("la_fija", "No se entiende qué dijo y no preguntó nada: lo que siempre viene al caso", "Ven {dia_a} acá al patio, pregunta por mí, {asesor}, y te ayudo con tu descuento."),
    ("la_fija_escribe", "No se entendió su audio, o vive lejos y no puede venir pronto", "¿Me escribes qué carrito buscas? Así te paso las fotos y el precio."),
    ("la_fija_con_cita", "Lo mismo, si ya quedó en venir", "Te espero {dia} acá en el patio, pregunta por mí y te ayudo con tu descuento."),
    ("si_compramos", "Pregunta si aquí se compran vehículos", "Sí compramos, a precio comercial según el modelo.\n\nMándame fotos, el año y el kilometraje."),
    ("sondea_cambio", "Una vez, al hablar de cuánto tiene o del precio: por si tiene algo para dar en parte de pago", "También recibo carros o motos en parte de pago, y si tienes uno que no ocupes te ayudo a venderlo."),
    ("solo_credito", "Solo busca crédito: se le dice esto y se aparta; a las semanas se le vuelve a escribir", "Financiamiento no manejo{trato}, es solo de contado. Cuando cuentes con el efectivo me escribes y te ayudo."),
    ("tiene_efectivo", "Pregunta por crédito, pero ya dijo que tiene algo de efectivo", "Financiamiento no manejo{trato}, es de contado, y con lo que tienes te ayudo a ver opciones."),
    ("relevo_quien", "Anunciaste algo y no lo mandaste: así se presenta por ti, si no lo habías hecho", "Mi nombre es {asesor}, soy de {negocio}."),
    ("relevo_ubicacion", "Anunciaste la ubicación y no la mandaste. Después van la dirección y el mapa", "Esta es la ubicación del patio{trato}:"),
    ("relevo_vehiculos", "Anunciaste los vehículos o el catálogo y no los mandaste", "Y estos son los carritos que tengo en venta:"),
    ("relevo_de_uno", "Prometiste las fotos o la información de uno y no las mandaste: las manda Órbita y cierra así", "¿Qué te parece{trato}? Ven {dia} a verlo y te ayudo con un descuento."),
    ("relevo_cierre_usted", "Para terminar, si le hablabas de usted", "Cuénteme{trato}, ¿me visitaría {dia_a} mismo? Atendemos hasta las {cierra}."),
    ("relevo_cierre_tu", "Para terminar, si le hablabas de tú", "Cuéntame{trato}, ¿me visitarías {dia_a} mismo? Atiendo hasta las {cierra}."),
    ("todas_las_fotos", "Ya tiene el PDF y lo vuelve a pedir: en su lugar van las fotos con precio de todos", "Estos son todos los carritos que tengo, con su precio:\n\n¿Cuál te interesa?\n---\nAhí van las fotos de todos con su precio:\n\n¿Cuál te gustó más?"),
    ("sin_catalogo", "Pide el catálogo y el PDF no está listo", "Dime qué carrito buscas y te paso fotos y precios.\n\n¿Qué modelo tienes en mente o hasta cuánto tienes pensado?"),
    ("sostener_audio", "Nadie ha podido oír su audio", "Disculpa, se me cortó el audio. ¿Me lo repites?"),
    ("sostener_foto", "Mandó una foto y nadie la ha visto", "Me llegó tu foto. ¿Qué te gustaría saber?"),
    ("sostener_oferta", "Ofreció un precio y nadie le ha contestado", "El precio lo conversamos viéndolo. ¿Qué día vienes?"),
    ("sostener_cambio", "Preguntó cuánto le dan por lo suyo y nadie le ha contestado", "Lo tuyo lo revisamos aquí para darte un buen valor. ¿Qué día lo traes?"),
    ("sostener_cita", "Pregunta por su visita y nadie se la ha confirmado", "Sí, te tengo anotado para {dia} a las {hora}. Si cambia algo te aviso por aquí."),
    ("sostener_persona", "Quiere hablar con una persona, o pregunta si habla con un programa, y nadie le ha contestado", "Por aquí te ayuda un asistente, con los datos al día. Ya le avisé a {asesor} para que te escriba."),
    ("sostener_duda", "Preguntó algo que Órbita no sabe y nadie le ha contestado", "Dame un momento, lo reviso bien y te escribo por aquí."),
    ("mas_fotos", "Contestó a la apertura: van las fotos que faltaban", "Ahí van más fotos."),
    ("trato_inicial", "Cómo tratar a quien todavía no se sabe cómo habla: «usted» o «tú». A quien usa usted siempre se le trata de usted, y a quien tutea, de tú", "usted"),
    ("agradece", "Agradece y se despide: una vez, y no se le escribe más", "Con gusto{trato}, aquí te espero."),
    ("agradece_info", "Agradece la información y no dice más: una sola vez", "Con gusto{trato}. Si te animas, ven a verlo y te ayudo con el precio."),
    ("compra_cerrada", "Se llevó el carro: cuando marcas la venta en su ficha", "Gracias por la compra{trato} {nombre}. Cualquier cosa con el carrito me escribes."),
];

/// La que vale: la del dueño o, si no la cambió, la de fábrica.
pub fn de<'a>(clave: &str, suyas: &'a [(String, String)]) -> &'a str {
    if let Some((_, t)) = suyas.iter().find(|x| x.0 == clave) {
        return t;
    }
    DE_FABRICA.iter().find(|x| x.0 == clave).map_or("", |x| x.2)
}

pub(crate) async fn ver(State(e): State<Estado>, yo: Yo) -> Result<Json<Value>, Fallo> {
    if yo.persona.rol != Rol::Dueno {
        return Err(Fallo::NoExiste);
    }
    let suyas = frases::listar(&e.0.base, yo.persona.empresa).await?;
    let v: Vec<_> = DE_FABRICA
        .iter()
        .map(|(clave, cuando, fabrica)| {
            json!({ "clave": clave, "cuando": cuando, "texto": de(clave, &suyas), "fabrica": fabrica, "propia": suyas.iter().any(|x| x.0 == *clave) })
        })
        .collect();
    Ok(Json(json!(v)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Escrita {
    clave: String,
    /// Vacío: vuelve a la de fábrica.
    texto: String,
}

pub(crate) async fn guardar(State(e): State<Estado>, yo: Yo, Json(d): Json<Escrita>) -> Result<Json<Value>, Fallo> {
    if !DE_FABRICA.iter().any(|x| x.0 == d.clave) {
        return Err(Fallo::Invalido("Esa frase no existe"));
    }
    if d.clave == "mapa" && !d.texto.trim().is_empty() && Punto::leer(&d.texto).is_none() {
        return Err(Fallo::Invalido("Escribe la latitud y la longitud, por ejemplo: -0.25, -78.5"));
    }
    frases::guardar(&e.0.base, &yo.persona, &d.clave, &d.texto).await?.map_err(Fallo::Invalido)?;
    ver(State(e), yo).await
}
