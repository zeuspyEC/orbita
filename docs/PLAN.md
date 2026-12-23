# Plan

Una línea está «Hecha» solo si se comprobó funcionando. «Con datos inventados» significa que falta verla con un teléfono real.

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
| Cliente que pregunta por un vehículo: su ficha en PDF (fecha, datos, deuda y fotos), la foto con precio con la ficha de pie y sus demás fotos, una vez al día | Hecha con datos de prueba; falta la prueba real |
| Cliente que pide fotos: solo las fotos, la primera con precio, sin el PDF | Hecha con datos de prueba |
| Foto con precio de la publicación «General» del catálogo conectado | Órbita lista para leerla; falta que el catálogo la sirva desde su servidor |
| Ritmo de envíos: lo de un cliente va junto; entre clientes, 8 s | Hecha |
| Escribir a números nuevos con «{saludo}» según la hora, y que Órbita siga sola | Hecha (Escribir a varios, opción «que siga») |
| Escribirse en el chat del propio número, para probar sin molestar a nadie | Hecha |
| Importar un chat exportado | Con datos inventados |
| Entrar desde la pantalla con QR o código, y varios números | Hecha por QR con un teléfono real, y reconecta sin pedir otro. El código, con datos inventados |
| Enviar, siempre a mano | Con datos inventados. Apagado; falta el primer envío real, que autoriza el dueño |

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
| Responder sola por regla, para todos o por chat, y pedir ayuda cuando no sabe | Hecha. Falta un envío real |
| Seguimiento de quien no contesta y retomar a los días | Hecha. Falta un envío real |
| Entender notas de voz y contestar a lo que dicen | Hecha. Cómo se eligió el modelo: [VOZ.md](VOZ.md) |
| Recomendar por presupuesto, caja, combustible, tipo y año | Hecha |
| Avisar a un cliente cuando llegue lo que buscaba | Idea |
| Agenda de citas con recordatorio | Idea. Hoy la cita se anota en la ficha, como seguimiento con fecha |
| Panel con tiempos de respuesta y ventas por origen | Idea |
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

Escribir a varios, con límite de ritmo, tope diario y botón de parar: hecha. Falta un envío real.

## 7. Respuestas inteligentes y naturales (siguiente etapa; ver VISION.md)

| Qué | Estado |
|---|---|
| Base de conocimiento editable (tabla + CSV) sacada de los chats reales | Pendiente |
| Entender con faltas de ortografía: reglas + parecido de texto | Parcial (reglas y normalización) |
| Averiguar vehículo, presupuesto, forma de pago y si tiene vehículo para parte de pago, venta o compra | Pendiente |
| Decir una sola vez por quién preguntar al llegar | Pendiente |
| Apagarse sola en el chat cuando el cliente ya está caliente y avisar al dueño | Pendiente |
| Si el cliente insiste y el dueño no contesta: mantener sin prometer y volver a avisar | Pendiente |
| Redacción natural con varias formas y tono del dueño | Parcial |
| Prueba en vivo: el dueño hace de cliente desde su número y critica | Pendiente |
| Auditorías periódicas de los chats nuevos para ampliar la base | Pendiente |

## 8. Llegar a la cita (etapa del 21-dic-2026)

### Reglas

**Iniciar conversaciones**
- **R1.** Solo se escribe a números que el dueño puso y confirmó. Preparar no envía; enviar es un botón aparte.
- **R2.** El contexto es una nota interna: nunca se copia al cliente. De ahí se saca de dónde viene, qué vehículo miraba,
  cuánto tiene y si daría algo en parte de pago. Lo que no está en el contexto no se afirma («hablamos por Messenger» solo
  si el dueño lo dijo).
- **R3.** Se saluda por el nombre si lo escribió el dueño, o si el que da WhatsApp suena a nombre de persona.
- **R0. Jamás a varias personas al mismo tiempo.** Es la regla principal del negocio, también en las pruebas. Todo pasa por una
  cola por número: se termina con una persona antes de empezar con otra, y entre contactos nuevos pasan de 4 a 9 minutos.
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
  clientes que no vio. A GitHub sube el código; fuera de la PC, nunca un dato personal.
- **R16.** Se mide la **intención de compra**, no la cantidad de mensajes: con quien está listo se va directo a la cita; a quien
  solo mira se le pregunta qué necesita y no se le insiste.

**Medir**
- **R13.** De cada envío queda qué gancho se usó. Con al menos 8 envíos de cada uno, el que más respuestas consigue sale más.
- **R14.** Tiempos de respuesta, ayudas sin atender, naturalidad y embudo se ven en una pantalla, con el número de casos al lado.

### Etapas

| # | Qué | Estado |
|---|---|---|
| 8.1 | Iniciar conversaciones: número, nombre, contexto, vista previa y piloto | En curso |
| 8.2 | Puntaje de naturalidad y freno (R7, R8) | En curso |
| 8.3 | Retomar cuando nadie interviene (R9 a R12) | En curso |
| 8.4 | Medición (R13, R14) | En curso |
| 8.4b | Seguimiento centralizado, con su propio plan: [SEGUIMIENTO.md](SEGUIMIENTO.md) | En curso |
| 8.5 | Agenda de citas: entender el día y la hora, confirmar con un toque y recordar | Pendiente |
| 8.6 | Entrar desde el teléfono por la red privada (Tailscale) | Pendiente |
| 8.7 | Que la galaxia no se coma el procesador (medido: 1,7 núcleos de 2 sin que nadie la mire) | Pendiente |
| 8.8 | Versión funcional instalada y probada por el dueño | Pendiente |
| 8.9 | Rediseño de la capa visual, con teléfono de verdad | Pendiente; no empieza antes de 8.8 |
| 8.10 | Conectores de Meta (Messenger, Instagram) en Rust, listos para cuando exista la aplicación | Pendiente |
| 8.11 | Comprensión con red neuronal propia: un modelo de lenguaje entrenado en Colab con los chats **sin datos personales**, que corre en la PC con el mismo motor del oído (`rten`) y mejora con cada mensaje | Pendiente |
| 8.12 | Que el oído acierte las marcas y modelos con ayuda del catálogo (hoy, 10 de 18) | Pendiente |
| 8.13 | «Responde todos los mensajes», con vigilancia en vivo (`orbita-servidor vigilar`) | Pendiente; lo decide el dueño |
