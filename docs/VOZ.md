# Cómo se eligió el oído de Órbita

Para contestar un audio hay que entenderlo bien. Se compararon cuatro modelos libres y gratuitos, **en la misma PC** (Intel
i5-7200U, 8 GB de memoria, sin tarjeta gráfica útil), con las **mismas grabaciones** y el mismo motor en Rust.

## Resultado

Palabras falladas de cada cien. Menos es mejor.

| | Parakeet v3 | Canary 180M Flash | Whisper small | Whisper base |
|---|---|---|---|---|
| Limpio (40) | **2,8** | 3,7 | 8,3 | 19,3 |
| Con ruido (8) | **4,7** | 5,2 | 12,4 | 74,1 |
| Rápido, ×1,35 (8) | **6,1** | 7,9 | 9,2 | 27,2 |
| Lento, ×0,78 (6) | **3,3** | **3,3** | 10,0 | 20,0 |
| Largo, más de un minuto (1) | **2,1** | 5,6 | 6,3 | 16,1 |
| Frases de compra de autos (25) | **4,0** | 10,3 | 9,4 | 20,5 |
| **Todo** (88) | **3,5** | 5,2 | 8,9 | 25,6 |
| Precios, montos y años bien | **7 de 7** | **7 de 7** | 6 de 7 | 6 de 7 |
| Marcas y modelos de auto bien | **10 de 18** | 7 de 18 | 7 de 18 | 4 de 18 |
| Se entiende lo mismo que pedía el cliente | **25 de 25** | 24 de 25 | 24 de 25 | 22 de 25 |
| Segundos de procesador por segundo de audio | 1,1 | **0,5** | 2,5 | 0,8 |
| Memoria media, MB | 998 | **282** | 690 | 361 |
| Memoria máxima, MB | 1540 | 490 | 800 | **391** |

Ninguno se cayó. Los segundos de procesador incluyen abrir el modelo una vez por tanda y se reparten entre cuatro hilos.

## Por qué Parakeet

Es el más preciso en todo, y el que menos cambia lo que el cliente quiso decir. Canary es más ligero y rápido, pero falla dos
veces y media más en las frases de este trabajo.

Su defecto era la memoria, y eso se arregló: con el modelo ya convertido en el disco, la misma tanda da **el mismo texto**, abre en 3
segundos en vez de 10, baja el máximo de 1540 a 1183 MB y gasta 0,8 segundos de procesador en vez de 1,0. Además vive en un
programa aparte que se cierra cuando no hay nada que oír, va con prioridad baja y no empieza si no hay 1,5 GB libres.

Lo que todavía le cuesta son las marcas («ilux», «gran vitara»). Por eso el catálogo se busca también por cómo suena.

## Cuándo se fía de lo que oyó

Cada texto sale con una certeza, y acierta: en las mismas 88 grabaciones, cuanto más alta, menos se equivoca.

| Certeza | Grabaciones | Palabras falladas de cada cien | La peor |
|---|---|---|---|
| 99 o más | 53 | 0,8 | 11 |
| 97 a 99 | 17 | 3,9 | 14 |
| 95 a 97 | 9 | 4,6 | 11 |
| 92 a 95 | 4 | 13,9 | 23 |
| 88 a 92 | 5 | 17,2 | 25 |

Pero fallar una palabra no es entender mal: en las 88, lo que pedía el cliente salió igual que en el texto original. Y los audios
de verdad, hablados sin leer, dan menos certeza: de 90 notas reales, la mitad quedó por debajo de 90,5. Leídas una a una, de 90 en
adelante se entiende lo que piden, y por debajo empiezan las frases sin sentido. Ese juicio es a ojo, no un porcentaje.

Por eso, desde **90** vale como si el cliente lo hubiera escrito. Por debajo se enseña a quien atiende, avisando de que puede tener
errores, y lo automático se calla y llama: se prefiere molestar a una persona antes que contestar a algo que nadie dijo. La
excepción (22-dic): de **80** a 89, si de lo oído sale con claridad qué quiere o qué día viene, se le contesta. Un cliente dijo que
iba el sábado, se oyó con 89 y se le pidió que lo escribiera.

## De cuánto en cuánto se escucha

Una nota larga se parte y cada trozo se escucha por separado. Hasta el 23-dic eran de 30 segundos, y con audios de verdad fallaba de una forma
que las grabaciones limpias no mostraban: a mitad de camino el modelo se pasaba al inglés y dejaba de escribir parte de lo dicho. Se midió con
las mismas quince notas reales, en la misma PC (i5-7200U, 8 GB, con el resto de Órbita en marcha):

| | Trozos de 30 s | Trozos de 8 s |
|---|---|---|
| Diez que se oían mal: certeza | 77,3 | **90,7** |
| Palabras que escribió | 845 | **1190** |
| Palabras en inglés | 122 | **1** |
| Cinco que ya se oían bien: certeza | **92,6** | 90,8 |
| Palabras que escribió | 286 | **331** |

En las que ya salían bien baja algo la certeza, porque a veces una palabra queda en el corte, pero aparece lo que antes faltaba. El corte cae donde
hay silencio, y un trozo con menos de 80 de certeza se vuelve a oír en dos mitades y se queda lo mejor. Tarda lo mismo que dura el audio, con
prioridad baja. El máximo pasó de tres a ocho minutos.

## Cómo se midió

- **Con texto de referencia:** 40 grabaciones en español latinoamericano de FLEURS (CC-BY-4.0), las mismas con ruido a 10 dB y a
  otras velocidades, y tres largas, de las que se usó una. Las 25 frases de autos se escribieron para esto.
- «Siete mil» y «7000» cuentan como iguales, y no se miran tildes ni signos.
- El medidor lanza cada tanda en un proceso nuevo y anota procesador y memoria.

**Límites, para no engañarse:**

- Las frases de autos las dicen voces sintéticas de España: pronuncian raro las marcas y no prueban el acento local.
- Las grabaciones con texto son lecturas, no conversación. Con audios reales se comprobó que funcione, pero sin una
  transcripción hecha por una persona no se les puede dar un porcentaje.
- La PC estaba en uso. Por eso se publica el procesador gastado y no el tiempo de reloj, que cambia con lo que haya abierto.

## De qué se encarga cada parte

El modelo viene entrenado: solo son sus pesos, con licencia [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/). Lo demás es
de aquí (`crates/voz`): leer el audio, el espectro, partir los largos por un silencio, la escritura, la certeza y el arreglo para
procesadores sin VNNI ([H-20](HISTORIAL.md)). Las operaciones las ejecuta [rten](https://crates.io/crates/rten), también en Rust.

## Contra lo que tenía guardado la 0.1.0 (25-dic-2026)

34 notas de voz reales vueltas a oír en esta PC (4 hilos, 8 GB, con Órbita en uso): las 19 guardadas con inglés y 15 que se oían bien.

| | Guardado por la 0.1.0 | Oído de la 0.2.0 |
|---|---:|---:|
| 19 con inglés: palabras inglesas | 754 | **3** |
| 19 con inglés: palabras escritas | 2.364 | **3.251** |
| 19 con inglés: certeza media | 71,4 | **90,0** |
| 15 bien oídas: palabras inglesas | 5 | **0** |
| 15 bien oídas: palabras escritas | 857 | 893 |
| 15 bien oídas: certeza media | 91,3 | 89,9 |

La certeza la pone cada programa a su manera: entre versiones sirve de orientación, no de nota. No hay una transcripción hecha a mano de estos audios, así que esto mide el idioma y cuánto se escribió, no cuántas palabras son exactas.
El veto de palabras inglesas del mismo día dio un texto idéntico en los 17 audios comparados.
