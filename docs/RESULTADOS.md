# Resultados

Lo que se ha medido, con su fecha y en qué condiciones. Se añade; no se borra lo anterior, aunque haya salido mal: así se ve de dónde viene cada
mejora y qué la dañó por un rato. Los chats con que se mide **no entran al repositorio**: aquí solo van los números.

Equipo de todas las mediciones: portátil Intel i5-7200U, 8 GB, con Órbita en uso.

## 1. El examen con chats reales

346 momentos de conversaciones de verdad, anotados a mano: qué tenía que hacer Órbita en cada uno. En 220 puede haber visto frases parecidas; los
otros 126 son de clientes de los que no aprendió nada. Se corre contra una copia de la base y no envía nada. **Ninguna versión se instala si un
caso que estaba bien sale mal:** se comparan uno por uno, no solo el total.

| Fecha | Hizo lo correcto (220) | Hizo lo correcto (126 que nunca vio) | Contestó sin deber (220) | Entendió el tema (220) |
|---|---|---|---|---|
| 21-dic, 6:48 | 193 (88 %) | 108 (86 %) | 9 | 87 % |
| 21-dic, 9:16 | 202 (92 %) | 107 (85 %) | 7 | 87 % |
| 21-dic, 21:38 | 204 (93 %) | 111 (88 %) | 5 | 90 % |
| 22-dic, 12:24 | 205 (93 %) | 112 (89 %) | 5 | 90 % |
| 22-dic, 20:02 | 205 (93 %) | 114 (90 %) | 7 | 90 % |
| 23-dic, 1:37 | **196 (89 %)** | 111 (88 %) | **16** | 92 % |
| 23-dic, 2:09 | 209 (95 %) | 113 (90 %) | 6 | 92 % |
| 23-dic, 8:07 | **203 (92 %)** | 115 (91 %) | **12** | 92 % |
| 23-dic, 8:19 | 207 (94 %) | 115 (91 %) | 8 | 92 % |
| 23-dic, 19:03 | 207 (94 %) | 115 (91 %) | 8 | 92 % |
| 24-dic, 9:52 (0.2.0) | 207 (94 %) | 115 (91 %) | 8 | 92 % |
| 25-dic, 7:40 (0.2.0, las redes de siempre) | 205 (93 %) | 114 (90 %) | 11 | 92 % |
| 25-dic (0.2.0, con el modelo de significado) | 204 (93 %) | **115 (91 %)** | 12 | 92 % |
| 25-dic, 11:14 (0.2.0, con el modelo y lo corregido en la mañana) | 203 (92 %) | **115 (91 %)** | 12 | 92 % |
| 26-dic, 2:00 (0.2.0, `a1d9d1c`) | 202 (92 %) | 114 (90 %) | 13 | 93 % |
| 26-dic, 2:31 (0.2.0, corregido H-296) | 202 (92 %) | **115 (91 %)** | 13 | 93 % |
| 26-dic, 2:33 (la misma, con el modelo de la ronda 4) | 201 (91 %) | 112 (89 %) | 14 | 93 % |
| 26-dic, 5:25 (corregidas las tandas S, T y U) | 202 (92 %) | **115 (91 %)** | 13 | 93 % |
| 26-dic, 6:37 (corregida la tanda V) | 202 (92 %) | **115 (91 %)** | 13 | 93 % |
| 26-dic, 8:04 (corregidas la W y la X) | 202 (92 %) | **115 (91 %)** | 13 | 93 % |

**Por tema no es parejo.** Catálogo, disponibilidad, despedida y saludo salen todos bien; cuando el cliente ofrece el suyo, solo 13 de 23 (57 %): en diez contesta y el examen esperaba que
llamara a una persona. Le siguen fotos (9 de 12) y contexto (26 de 31). El total de 92 % tapa esa diferencia.

**El 26-dic, la ronda 4 no se puso.** Suelta acierta más (71 % contra 64 %), pero dentro de Órbita daña cuatro casos y no arregla ninguno. Los 202 contra los 203 de antes son un cliente que
pregunta si la furgoneta anda bien de frenos: el examen esperaba a una persona y Órbita dice que no tiene ese dato y que lo consulta.

El 25-dic se corrieron las dos con la misma copia de la base. El total es igual, 319 de 346: el modelo gana un caso (un cobro ajeno que ahora pasa a una persona)
y pierde otro (una pregunta de frenos sin decir de qué carro: pregunta cuál, y el examen esperaba a una persona). **Con la regla de no dañar ninguno, todavía no se
instala.** De los tres que se perdieron desde el 24-dic, al menos uno es una falla real: a quien avisa que no puede pagar hasta fin de mes le pregunta qué carro busca.

El caso que baja de 204 a 203 no lo cambió el código: el examen se corre con la fecha de hoy, y un carro que se había vendido hacía menos de 48 horas dejó de contar como «recién
vendido». A las 10:48 sí se había dañado uno de verdad: la red se adelantaba en una charla que atendía una persona. Se limitó al primer mensaje y a las 11:14 ya estaba bien.

Las dos caídas del 23-dic son reglas nuevas que hacían contestar donde tocaba callar o llamar a una persona. El examen las vio en minutos y se
corrigieron. Del 209 al 207 hay dos casos en que ahora contesta ella y el examen esperaba a una persona: el dueño decidió el 22-dic que siguiera
atendiendo.

**Lo que este examen no mide:** formas nuevas de preguntar. Cada caso real que falla entra aparte, con su prueba ([HISTORIAL.md](HISTORIAL.md)), y
con variaciones de la misma frase.

## 1b. El simulacro: conversar de principio a fin (desde el 24-dic-2026)

El examen mira un momento de cada charla. Faltaba ver qué pasa **conversando de corrido**. En el simulacro, clientes inventados le escriben a una copia de la base, sin conexión
con WhatsApp, y cada respuesta depende de la anterior. Cada tanda nueva se escribe **antes** de ver qué contesta, y su primera pasada es la nota. Después, lo que falló se corrige y
esa tanda queda de guardia.

Hay un revisor automático (que no se repita, que no calle, que no pase de cuatro mensajes, que diga lo que debe). No basta: da por buenas respuestas que no lo son. Por eso las
conversaciones se leen una por una, y esa es la columna que cuenta.

| Tanda | Conversaciones | Primera vez, según el revisor | **Primera vez, leídas** | Después de corregir |
|---|---|---|---|---|
| A, lo de todos los días | 55, hoy 65 | 54 % | **40 %** | 98 % |
| B, nueva | 40 | 82 % | **55 %** | 100 % |
| C, nueva | 30 | 96 % | **53 %** | por correr |
| D, rara a propósito | 30 | 93 % | **40 %** | por correr |

Lo que dice: con lo que ya vio responde bien; con algo que nunca vio, bien la mitad de las veces. En las que falla, lo común ya no es callarse ni decir algo falso, sino contestar
otra cosa o pedir que se lo repitan. El 96 % del examen y este 50 % no se contradicen: los clientes de verdad preguntan casi siempre lo mismo, y estas conversaciones se escribieron
para que no fuera así.

### La misma prueba, con una vara más estricta (24-dic, en la tarde)

El revisor daba por buena una respuesta que contestaba otra cosa. Desde entonces cada turno dice de antemano qué tiene que llevar.

| Tanda nueva | Conversaciones | Bien la primera vez |
|---|---|---|
| E, parecida a un en vivo | 30 | 43 % |
| F, rara | 30 | 36 % |
| G, como un en vivo de verdad | 35 | 68 % |
| H, como un en vivo de verdad | 35 | 57 % |

**La 0.2.0 no llega todavía al 90 % que se le pide para instalarse.** Lo que ya vio lo contesta bien; con lo nuevo falla una de cada tres, o más. Corregir una tanda no asegura la siguiente.

### Primero los cimientos (25-dic)

El dueño pidió asegurar lo más simple antes de lo complejo. Tandas nuevas, con el modelo de significado, y con lo que debe llevar cada respuesta escrito antes de verla.

| Tanda nueva | Conversaciones | Bien la primera vez | Después de corregir |
|---|---|---|---|
| I, de un «hola» en adelante | 20 | sin anotar | 95 % |
| J, difícil: condiciones, frases a medias, señalar sin nombrar | 25 | 52 % | 92 % |
| K, lo básico: 26 temas dichos de 5 maneras | 130 | 86 % | 93 % |
| L, los mismos temas con otras palabras | 130 | **90 %** | 96 % |
| M, charlas completas de dos a seis turnos, del saludo a la cita | 20 | **70 %** | por correr |

De K a L sube de 86 a 90 % con frases que nunca vio: lo aprendido sirve para más que la frase corregida. La M es más dura, porque un solo turno flojo pierde la charla entera. Y al leerla
aparecieron tres respuestas malas que el revisor había dado por buenas; se corrigieron igual. En K, cuatro de las ocho que faltan son decisión del dueño, no falla: a quien pide hablar con una persona, o solo se despide, no se le contesta; en el primer caso se le avisa al dueño.

### Las más difíciles (25-dic, en la tarde)

Charlas de dos o tres turnos con conectores, señas sueltas, ideas a medias y cambios de idea. Aquí un solo turno flojo pierde la charla entera.

| Tanda nueva | Conversaciones | **Bien la primera vez** | Después de corregir |
|---|---|---|---|
| N | 20 | **40 %** (8) | 80 % |
| O | 20 | **35 %** (7) | 70 % |
| P | 20 | **20 %** (4) | 55 % |
| Q, conectores y señas | 20 | **35 %** (7) | 70 % |
| R, mitad sencillas y mitad enredadas | 20 | **50 %** (10) | por correr |

La R la había dado por buena en 14 el revisor automático; leídas una por una, cuatro de esas contestaban mal, y la nota es 10. Tiene charlas sencillas, así que tampoco se puede comparar de igual a
igual con las otras.

**La columna que cuenta es la primera, y sube poco.** Corregir una tanda la mejora a ella y menos a la siguiente: con lo simple Órbita anda cerca del 90 %, con lo enredado acierta entre una de cada
tres y la mitad.

El examen con chats reales, después de esos cambios: 203 de 220 en los que enseñan y 115 de 126 en los que solo evalúan, igual que antes y sin ninguno dañado. A media tarde se había dañado uno, H-276; se corrigió y se
repitió el examen entero. Las tandas que ya estaban bien no bajaron: M 17 de 20, J 23 de 25, I 19 de 20.

### Con el patio de verdad (26-dic, madrugada)

Veinte charlas nuevas por tanda, selladas con su huella antes de correrlas, contra una copia de la base de ese día: mitad de todos los días y mitad enredadas. Se leen una por una. Para instalar
hacen falta 12 bien **y ninguna falla grave** (callar, inventar, ofrecer lo vendido, pasar el mínimo, repetir una pregunta o mandar todo el catálogo sin que lo pidan).

| Tanda nueva | Revisor | **Leídas, primera vez** | Fallas graves | Repetida después de corregir |
|---|---|---|---|---|
| S | 12 | **10 de 20** | sí | 17 |
| T | 14 | **12 de 20** | sí: repitió una pregunta | 17 |
| U | 14 | **12 de 20** | sí: dejó una sin respuesta | 16 |
| V | 13 | **12 de 20** | sí: una sin respuesta, y dos veces todo el catálogo sin pedirlo | 19, según el revisor |
| W | 14 | **12 de 20** | sí: tres sin respuesta | 17, según el revisor |
| X | 15 | **11 de 20** | sí: todo el catálogo a quien solo dijo que vio el anuncio. Nadie quedó sin respuesta | 20, según el revisor |
| Y | 12 | **10 de 20** | ninguna | por correr |

**La nota no sube de una tanda a la otra: 10, 12, 12, 12, 12, 11, 10.** Lo que sí bajó son las fallas graves: la Y es la primera sin ninguna. Lo que ya se corrigió queda bien, y lo nuevo se queda en seis de cada diez. Por eso la 0.2.0 no se ha instalado.
La última columna no es una nota: son charlas que ya se habían visto.

### Con y sin el modelo de significado (25-dic)

Tandas que ya se habían corrido antes: sirven para comparar las dos formas, no como nota de primera vez.

| Tanda | Las redes de siempre | Con el modelo |
|---|---|---|
| F, rara (30) | 25 | **26** |
| H, como un en vivo de verdad (35) | 21 | **23** |

Ninguna conversación que estaba bien salió mal en estas dos. Suma, pero poco: lo que falta aquí es sobre todo qué contestar, no entender.

## 2. Las pruebas automáticas

Con datos inventados y una base que se crea y se borra. Corren aquí y en GitHub antes de instalar.

| Fecha | Cuántas pasan |
|---|---|
| 20-dic | 196 |
| 21-dic | 194: se juntaron varias |
| 23-dic, 19:03 | 403 |
| 23-dic, 20:49 | 409 |
| 24-dic, 9:50 | 419 |
| 24-dic, 22:54 | 482 |
| 24-dic, medianoche | 483, y los 43 casos en Chrome |
| 25-dic, 21:56 | 514 pasan y 24 fallan: entraron de golpe las reglas de los 28 casos y las del contrato |
| 25-dic, 22:47 | 536 pasan y 3 fallan |
| 25-dic, 23:49 | 541 pasan y 1 falla |
| 26-dic, 0:48 | 546 pasan, 0 fallan (1 apartada: necesita la base privada de casos), y los 44 casos en Chrome |

Además, el recorrido de 43 pantallas en Chrome, en cuatro tamaños y tres ambientes.

## 3. En el negocio, día por día

Lo cuenta ella misma cada madrugada ([CEREBRO.md](CEREBRO.md)).

| Día | De lo que pidieron, contestó sola | Cuánto esperaron, por lo general | Le siguieron conversando |
|---|---|---|---|
| 21-dic | 25 % (recién encendida) | 194 s | 33 % |
| 22-dic | 72 % | 37 s | 58 % |
| 23-dic | 71 % | 13 s | 92 % |

Son tres días y pocos mensajes: marcan el rumbo, no un porcentaje fijo. Desde el 26-dic sale además una nota de 0 a 100 cada cinco días.

## 4. Escribir primero

| Qué | Resultado |
|---|---|
| Catálogo en PDF sin una palabra (antes de Órbita) | contestó 1 de 83 |
| Un texto a quien se había callado (antes de Órbita) | contestaron 10 de 16 |
| 22-dic: retomar a quienes habían preguntado, de uno en uno | contestaron 23 de 114 (20 %) |
| 22 al 24-dic: insistirle a quien no contestó eso | 0 de 7 respuestas buenas, y un reclamo |

De la última fila salió la regla del 24-dic: a quien no contestó cuando se le volvió a escribir, no se le insiste ([SEGUIMIENTO.md](SEGUIMIENTO.md)).

## 5. El oído

Cómo se eligió y todas sus tablas, en [VOZ.md](VOZ.md). Lo último, del 23-dic, con quince notas reales: en las diez que se oían mal la certeza pasó
de 77,3 a **90,7**, y las palabras escritas en inglés, de 122 a **1**.

## 6. La red que entiende lo mal escrito

Contra modelos ya hechos y cómo aprende, en [RED.md](RED.md): 1,7 MB, 81 % de lo que las reglas no entendían, y 51 de 51 cuando está segura.

Desde el 25-dic, con el modelo de significado al lado: en 199 mensajes difíciles que nunca vio, la primera opción pasa de 123 a **158**; en 201 reales, de 155 a **163**.

**Cuarta ronda en Colab (25-dic, en la tarde).** 517 mensajes reales para aprender, contra 386 en la mañana, y el mismo examen de 201 que no están en lo que estudia. Media de tres semillas:

| | Mañana | Tarde |
|---|---|---|
| Acierta el tema a la primera | 66,7 % | **71,3 %** |
| Ya reducido, como correría en la PC | 64,2 % | **71,1 %** (143 de 201) |

Cuando está seguro (0,9 o más) acertó 56 de 56; desde 0,8, 90 de 94. **Todavía no está integrado:** falta medirlo dentro de Órbita y que no dañe nada.

## Cómo se repite

```bash
ORBITA_PG_BIN=<...> bash pruebas.sh                    # las automáticas
ORBITA_PG_BIN=<...> bash pruebas-interfaz.sh           # las pantallas
cargo run -p orbita-red --example entrenar -- --examen examen.json --ver
```

El examen con chats reales y sus guiones son privados: viven fuera del repositorio.
