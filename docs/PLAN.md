# Plan

Una línea está «Hecha» solo si se comprobó funcionando. «Con datos inventados» significa que falta verla con un teléfono real. «En uso»: la
usan clientes de verdad en un negocio, desde el 22-dic-2026. Puesto al día el 25-dic-2026.

## 1. Núcleo

| Tarea | Estado |
|---|---|
| Esquema de datos, mensajes sin duplicar, auditoría que no se puede modificar | Hecha |
| Servidor con sesiones, separación entre empresas y tiempo real | Hecha |
| Cola de tareas con estados explícitos | Hecha; la ejecuta el conector, de una en una |
| Copias de seguridad diarias y restauración comprobada | Hecha, también con una copia de la base real |
| Que la copia diaria nunca borre las hechas a mano o antes de migrar | Hecha (H-33) |
| Cambiar la contraseña desde la pantalla, y desde la consola si se olvida | Hecha: pide la actual y cierra las demás sesiones. En la consola, `orbita-servidor nueva-clave EMPRESA` |
| Un solo programa que enciende todo, con icono junto al reloj, ventana propia y arranque con la PC | Hecha en Windows. La ventana la pone Chrome o Edge |

## 2. WhatsApp

| Tarea | Estado |
|---|---|
| Vincular por QR | Hecha con un teléfono real |
| Historial que entrega el teléfono al vincular | Hecha con un teléfono real |
| Recibir en vivo, guardar antes de confirmar y recuperarse si la base se apaga | Hecha con un teléfono real; ediciones y lecturas, con datos inventados |
| Mensajes editados, eliminados o ilegibles: queda constancia de todos | Hecha |
| Nombre de los grupos y de quienes escriben en ellos | Con datos inventados |
| Fotos, audios y documentos: lo reciente baja solo, lo demás al pedirlo | Hecha con un teléfono real. Lo que WhatsApp ya borró se le pide solo al teléfono (H-34) |
| Adjuntar desde la PC una foto, un video, un audio o un documento (hasta 16 MB) | Hecha; se reconoce por lo que contiene. Un audio Opus sale como nota de voz |
| Respuestas rápidas: «/» y unas letras en la caja de escribir | Hecha |
| Cliente que pregunta por un vehículo: su ficha en PDF (fecha, datos, deuda y fotos), la foto con precio con la ficha de pie y sus demás fotos, una vez al día | En uso |
| Cliente que pide fotos: solo las fotos, la primera con precio, sin el PDF | En uso |
| Foto con precio de la publicación «General» del catálogo conectado | En uso |
| Catálogo general en PDF, el del catálogo conectado | En uso. Lo arma ese sistema al abrirlo; falta que se rehaga solo |
| Ritmo de envíos: una sola cola por número, y minutos entre una persona y otra cuando se escribe primero | En uso |
| Escribir a números nuevos con «{saludo}» según la hora, y que Órbita siga sola | En uso (Escribir a varios, opción «que siga») |
| Escribirse en el chat del propio número, para probar sin molestar a nadie | Hecha |
| Importar un chat exportado | Con datos inventados |
| Entrar desde la pantalla con QR o código, y varios números | Hecha por QR con un teléfono real, y reconecta sin pedir otro. El código, con datos inventados |
| Enviar: a mano y sola | En uso. De fábrica viene apagado; lo enciende el dueño |

## 3. Interfaz

| Tarea | Estado |
|---|---|
| Galaxia de canales y clientes, bandeja, conversación, búsqueda, atajos, temas, teléfono | Hecha |
| Ficha del cliente: notas, etiquetas y seguimiento | Hecha |
| Separar a quién toca responder de quién ya tiene respuesta | Hecha |
| Primer arranque sin usar la terminal | Hecha |

## 4. Automatizaciones

| Tarea | Estado |
|---|---|
| Entender qué pide el cliente y mostrarlo | Hecha. Incluye avalúo, forma de pago y cliente molesto, que pasa a una persona |
| Proponer una respuesta para que una persona la edite y la envíe | Hecha |
| Responder sola, para todos o por chat, y preguntarle al dueño lo que no sabe | En uso |
| Seguimiento de quien no contesta y retomar a los días | En uso: [SEGUIMIENTO.md](SEGUIMIENTO.md) |
| Entender notas de voz y contestar a lo que dicen | En uso. Cómo se eligió el modelo: [VOZ.md](VOZ.md) |
| Recomendar por presupuesto, caja, combustible, tipo, tracción y año | En uso |
| Avisar a un cliente cuando llegue lo que buscaba | En uso |
| Agenda de citas: acuerda el día, lo confirma, lo recuerda y avisa si ese día no se atiende | En uso |
| Lo que el dueño ordena en su propio chat, escrito o en audio | En uso: [CEREBRO.md](CEREBRO.md) |
| Reservas, abonos y papeles de cada venta | Con datos inventados y con una copia de la base; falta el primer trato real: [TRATOS.md](TRATOS.md) |
| Que lo reservado o vendido quede igual en el catálogo conectado | Con datos inventados |
| Tiempos de respuesta, cómo trabajó y qué aprendió, en «Citas y avance» | En uso |
| Ventas por origen, y predecir quién va a venir | Idea |
| Aviso de Windows con la ventana cerrada | Idea |
| Aviso cuando alguien escribe y recordatorio diario de seguimiento, con la ventana abierta | Hecha |

## 5. Más canales

Todos entran por el mismo modelo: una conexión, un contacto y una conversación. Un contacto puede tener varias identidades.

| Canal | Qué necesita | Estado |
|---|---|---|
| Facebook | Publicar anuncios y catálogo, ver comentarios y saber qué publicación trajo a cada cliente | Pendiente |
| Messenger | Aplicación de Meta con permisos aprobados | Pendiente |
| Instagram | Lo mismo, con una cuenta profesional | Pendiente |
| TikTok | Cuenta de empresa verificada y solicitud aprobada | Pendiente |

Requisitos, límites y fuentes: [INTEGRACIONES.md](INTEGRACIONES.md).

## 6. Campañas

Escribir a varios, con límite de ritmo, tope diario y botón de parar: en uso. La del 22-dic retomó a más de cien clientes de uno en uno.

## 7. Respuestas inteligentes y naturales (ver VISION.md)

| Qué | Estado |
|---|---|
| Recordar lo que el dueño contesta de un vehículo o del negocio, y usarlo con el siguiente | En uso |
| Entender con faltas de ortografía: reglas, cómo suena y una red propia ([RED.md](RED.md)) | En uso |
| Averiguar vehículo, presupuesto, forma de pago y si tiene vehículo para parte de pago, venta o compra | En uso |
| Decir una sola vez por quién preguntar al llegar | En uso |
| Con el cliente decidido: sigue atendiendo y le avisa al dueño. Antes se callaba; lo cambió el dueño el 22-dic | En uso |
| Si el cliente insiste y el dueño no contesta: mantener sin prometer y volver a avisar | En uso |
| Redacción natural con varias formas y tono del dueño | En uso; se afina con cada caso |
| Prueba en vivo: el dueño hace de cliente desde su número y critica | Hecha el 21-dic |
| Examen con chats reales, siempre en esta PC, para saber si un cambio mejora o empeora | En uso; se corre antes de instalar |
| Una nota de 0 a 100 cada cinco días, con la lista de lo que falló | Con datos inventados; la primera de verdad sale el 26-dic |

## 8. Llegar a la cita (etapa del 21-dic-2026)

### Reglas

**Iniciar conversaciones**
- **R1.** Solo se escribe a números que el dueño puso y confirmó. Preparar no envía; enviar es un botón aparte.
- **R2.** El contexto es una nota interna: nunca se copia al cliente. De ahí se saca de dónde viene, qué vehículo miraba,
  cuánto tiene y si daría algo en parte de pago. Lo que no está en el contexto no se afirma («hablamos por Messenger» solo
  si el dueño lo dijo).
- **R3.** Se saluda por el nombre si lo escribió el dueño, o si el que da WhatsApp suena a nombre de persona.
- **R0. Jamás a varias personas al mismo tiempo.** Es la regla principal del negocio, también en las pruebas. Todo pasa por una
  cola por número: se termina con una persona antes de empezar con otra, y entre contactos nuevos pasan de 2 a 4 minutos (hasta el 22-dic, de 4 a 9).
- **R4.** El primer contacto es corto: saludo con lo que se sabe, hasta 3 fotos, la ficha y **una** pregunta. Las demás
  fotos van cuando conteste. WhatsApp cuenta cada mensaje a quien no ha respondido. El PDF **nunca va solo**: medido, lo
  contesta 1 de 83; un texto, 10 de 16.
- **R5.** Si ya se hablaba con ese número, se retoma lo hablado; no se presenta de nuevo. Si está ignorado, cerrado o
  habló hace menos de 12 horas, no se le escribe y se dice por qué.
- **R6.** Vehículo que ya no está: «reservado» y similares. Si deja de estar entre preparar y enviar, ese envío se salta.

**Naturalidad**
- **R7.** Cada mensaje automático lleva un puntaje de 0 a 100 con sus motivos. Con menos de 70 no sale: lo ve una persona.
- **R8.** El puntaje es una cuenta fija y explicable (largo, preguntas, repetición, trato, frases de máquina, marcas sin
  llenar), calibrada con 674 mensajes reales del dueño: la mitad tiene 4 palabras o menos y nueve de cada diez, 11 o menos. Se
  copia el ritmo, no la ortografía: Órbita escribe bien. No es una opinión de un modelo.

**Cuando hace falta una persona y no aparece**
- **R9.** Lo comprometedor (rebajas, ofertas, avalúos, reclamos, fecha de la visita) llama a una persona. Órbita no lo decide.
- **R10.** Si el cliente **vuelve a escribir** y nadie contestó en 10 minutos (se ajusta; 0 lo apaga), Órbita retoma: contesta
  lo que sí sabe, o sostiene la conversación sin prometer nada. El aviso a la persona sigue puesto.
- **R11.** Sostener se dice una vez por asunto. Nunca «enseguida» ni una excusa falsa.
- **R12.** Si la conversación la llevaba una persona, Órbita respeta la pausa configurada (60 min) y después aplica R10. Con
  «Apagadas aquí» no se mete nunca.

**Aprender**
- **R15.** Cada dato nuevo mejora el motor, y los chats se estudian en esta PC. Lo aprendido manda solo si acierta más con
  clientes que no vio. A GitHub suben el código y los resultados, nunca un chat. Para entrenar, los chats reales pueden ir al Colab del dueño (24-dic).
- **R16.** Se mide la **intención de compra**, no la cantidad de mensajes: con quien está listo se va directo a la cita; a quien
  solo mira se le pregunta qué necesita y no se le insiste.

**Medir**
- **R13.** De cada envío queda qué gancho se usó. Con al menos 8 envíos de cada uno, el que más respuestas consigue sale más.
- **R14.** Tiempos de respuesta, ayudas sin atender, naturalidad y embudo se ven en una pantalla, con el número de casos al lado.

### Etapas

| # | Qué | Estado |
|---|---|---|
| 8.1 | Iniciar conversaciones: número, nombre, contexto, vista previa y piloto | En uso |
| 8.2 | Puntaje de naturalidad y freno (R7, R8) | En uso |
| 8.3 | Retomar cuando nadie interviene (R9 a R12) | En uso |
| 8.4 | Medición (R13, R14) | En uso |
| 8.4b | Seguimiento centralizado, con su propio plan: [SEGUIMIENTO.md](SEGUIMIENTO.md) | En uso |
| 8.5 | Agenda de citas: entender el día y la hora, confirmar y recordar | En uso |
| 8.6 | Entrar desde el teléfono por la red privada (Tailscale), con aplicación propia: [MOVIL.md](MOVIL.md) | Hecha; falta probarla en un teléfono real |
| 8.7 | Que la galaxia no se coma el procesador (medido: 1,7 núcleos de 2 sin que nadie la mire) | Pendiente |
| 8.8 | Versión funcional instalada y probada por el dueño | Hecha: contesta sola desde el 22-dic |
| 8.9 | Rediseño de la capa visual, con teléfono de verdad | Pendiente; no empieza antes de 8.8 |
| 8.10 | Conectores de Meta (Messenger, Instagram) en Rust, listos para cuando exista la aplicación | Pendiente |
| 8.11 | Comprensión con red neuronal propia: un modelo de lenguaje entrenado en Colab con los chats reales (autorizado por el dueño el 24-dic), que corre en la PC con el mismo motor del oído (`rten`) y mejora con cada mensaje | Pendiente: 9.9 a 9.14. Mientras tanto, una [red propia](RED.md) de 1,7 MB que se entrena aquí, en uso |
| 8.12 | Que el oído acierte las marcas y modelos con ayuda del catálogo | En parte: se buscan también por cómo suenan y se corrigen las que más se oyen mal |
| 8.13 | «Responde todos los mensajes» | En uso, por decisión del dueño del 22-dic. Quedan fuera los ignorados |

## 9. Enseñarle a actuar sola (etapa del 24-dic-2026)

El dueño fue claro: Órbita acierta porque los casos se repiten, y ante algo nuevo le falta mucho. La meta es que resuelva sola lo que hoy resuelve una persona con
un poco de contexto.

| # | Qué | Estado |
|---|---|---|
| 9.1 | Mirar toda la conversación antes de contestar: no preguntar lo que ya dijo ni repetir lo que se acaba de preguntar | Hecha, con datos inventados |
| 9.2 | Lecciones con rodeos y variaciones, y un examen ciego que nunca se estudia: [RED.md](RED.md) | Hecha; se sigue ampliando |
| 9.3 | Conocer el Ecuador: provincias, cantones, parroquias, tiempos y terminales | Hecha, con datos inventados |
| 9.4 | Leer las capturas de las fichas propias | Hecha, con datos inventados |
| 9.5 | Simulacro: clientes inventados que conversan de principio a fin con una copia, revisados turno por turno | En curso |
| 9.5b | Primero los cimientos: lo más simple dicho de muchas maneras, y después razonar juntando el mensaje con lo que se venía hablando (pedido del dueño, 25-dic) | En curso: tandas I a N en [RESULTADOS.md](RESULTADOS.md) |
| 9.6 | Aprender de lo que contesta el dueño: comparar cada respuesta suya con la que habría dado Órbita y proponerle lo que se puede repetir | Pendiente |
| 9.7 | Elegir qué hacer con lo aprendido de conversaciones enteras (qué funcionó y qué no), no solo entender el mensaje | Pendiente |
| 9.8 | Instalar solo si el examen independiente pasa del 90 % en **cada** tipo de caso | Regla del dueño |

### Entender y redactar con modelos propios (aprobado por el dueño el 24-dic-2026)

Medido ese día, solo textos: los del dueño desde el teléfono tienen 4 palabras (mediana) y el 80 % son distintos; los de Órbita, 11 palabras y 46 %.
Pero lo que más falla con conversaciones nuevas es entender, no redactar. Por eso va en este orden.

| # | Qué | Con qué | Estado |
|---|---|---|---|
| 9.9 | Dataset de los chats reales, repartido por conversación: ninguna está a la vez en estudio y en examen | Rust (`crates/dataset`) | Hecho el 24-dic |
| 9.10 | Ajustar un modelo de significado y unirlo a la red de hoy | Python en Colab; en la PC, Rust (`rten`) | Hecho el 25-dic: entrenado con los chats reales y unido a la red ([RED.md](RED.md)). El caso real que salía peor quedó resuelto ese mismo día. Informe: [ENTRENAMIENTO.md](ENTRENAMIENTO.md). Falta la ronda 3 e instalarlo |
| 9.11 | Banco de frases con el estilo del dueño, elegidas sin repetir | Python en Colab; Rust | Pendiente |
| 9.12 | Verificador: ningún precio, vehículo, día ni promesa que no estuviera en lo decidido | Rust | Pendiente |
| 9.13 | Redactor en vivo, solo si le gana al banco y ocupa como mucho 1,2 GB | `llama.cpp`, en un proceso aparte | Pendiente |
| 9.14 | Prueba a ciegas: 60 pares, la respuesta del dueño y la de Órbita | El dueño | Pendiente |

## 10. Lo que se trajo de XChat (revisado el 24-dic-2026)

XChat fue el sistema anterior. Se revisó su código buscando qué servía aquí antes de dejarlo guardado. Lo que ya hace Órbita (etiquetas, respuestas rápidas, varios
números, catálogo, envíos uno por uno, transcribir audios) no se repite.

| Función | Para qué serviría | Decisión |
|---|---|---|
| Programar un mensaje para un día y una hora | «El domingo en la noche te escribo»: que lo pueda dejar listo una persona, no solo Órbita con las visitas | Se adopta |
| Borrar un mensaje ya enviado | Corregir una respuesta equivocada antes de que confunda al cliente | Se adopta |
| Nota de 1 a 5 después de atender | Saber qué piensa el cliente, no solo si contestó. Una vez y solo a quien compró o vino | Se adopta, más adelante |
| Motivo al cerrar una conversación | Aprender por qué no se vendió | Se adopta: alimenta 9.7 |
| Historial de llamadas | Devolver una llamada perdida con un mensaje | Se estudia |
| Varias personas atendiendo, por áreas | Un negocio con más de un asesor | Cuando entre el segundo negocio |
| Tablero por etapas, tareas, avisos internos, cumpleaños, facturación, revendedores | Son de un programa que se alquila a muchas empresas | No se adopta |
| Constructor de flujos con cajas y flechas, robots de terceros | Órbita decide con reglas, casos y su propia red | No se adopta |

## 11. Segundo plan: qué está, qué falta y qué conviene (pedido por el dueño, 25-dic-2026)

«Está» quiere decir que tiene su prueba automática. Las notas, en [RESULTADOS.md](RESULTADOS.md).

### Está

| Qué | Detalle |
|---|---|
| Buscar antes de negar | Por marca, modelo, señas y cómo suena; solo se ofrecen los que tienen relación con lo que pidió |
| Leer la frase entera y lo anterior | Conectores, descartes («que no sea»), correcciones, dinero dicho antes, saludo a media charla |
| Segunda cita a quien no vino, y a quien cuenta que sí fue | Sin interrogarlo |
| Capturas de Messenger | «Subir capturas de Messenger»: el carro queda guardado con el cliente |
| Interés y carro que busca, a la derecha de cada chat | Tres barritas y el nombre del vehículo |
| Oír sin inglés | [VOZ.md](VOZ.md) |

### Falta

| Orden | Qué | Por qué va ahí |
|---|---|---|
| 1 | Subir la nota de las conversaciones nuevas y enredadas | Es lo que decide si puede ir sola |
| 2 | Una reserva nueva de mensajes reales y la matriz de confusión | La de 201 ya se miró varias veces |
| 3 | Leer mejor las capturas y las fotos, con medición antes y después | Hoy no hay una nota de eso |
| 4 | Comparar cada noche lo que contestó el dueño con lo que habría dicho Órbita (9.6) | Es como aprende sola |
| 5 | Banco de frases con su estilo y verificador (9.11 y 9.12) | Humaniza sin inventar |
| 6 | Redactor en vivo (9.13) y prueba a ciegas (9.14) | Solo si gana |

### Conviene

- Anotar en AutoPublicador el mínimo de cada carro: sin él, Órbita no baja nada y solo avisa.
- Anotar ahí los detalles (golpes, llantas, motor): es lo que más preguntan y hoy se contesta «se lo confirmo».
- Borrar mensajes enviados y programar uno para un día (sección 10).
- Más memoria en la PC: con 8 GB hay que hacer una sola cosa pesada a la vez.
