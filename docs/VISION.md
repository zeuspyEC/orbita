# Visión: un asistente de ventas que aprende de las conversaciones reales

Lo que el dueño quiere lograr con Órbita (20-dic-2026). Todo lo demás se mide contra esto.

**Cómo leerlo:** se conserva lo que se pidió cada día. Lo que él cambió después está en
[Lo que fue cambiando](#lo-que-fue-cambiando), y eso manda.

## El objetivo

Que Órbita converse con cada cliente de WhatsApp de forma **natural, amable y genuina**, nunca robótica, y lo lleve a
**concretar una cita en el patio**. En el camino averigua, sin interrogar:

- **qué vehículo** le interesa;
- **cuánto presupuesto** tiene;
- **cómo pagaría**: contado (efectivo o tarjeta). No hay financiamiento;
- **si tiene un vehículo o una moto que no use**. Se le ofrece tomarlo como **parte de pago**, **ayudarle a venderlo**
  para que lo haga efectivo o, si está en muy buen estado, que **el patio se lo compre**. Esto es real: así funciona el negocio.

Cuando el cliente ya viene, basta decirle **una vez** por quién preguntar al llegar. No se repite.

## Hacia dónde va (dueño, 24-dic-2026)

Órbita es un **ecosistema para cualquier rubro**. Hoy se alimenta y se perfecciona en la venta de vehículos, con clientes de verdad. Más adelante sale una versión
para el público: se le pone el rubro y el cerebro ya sabe conversar, negociar, iniciar una charla y llevarla a una cita como se le está enseñando aquí.

- **Lo principal es el cerebro.** Conectar otros programas, el catálogo o la galaxia son partes que lo acompañan.
- **Pero la base tiene que ser sólida**: si lo que se usa todos los días no está bien, lo demás no se sostiene. Se perfecciona sobre la marcha.
- **La base es ecuatoriana, a propósito**: cómo se habla aquí, los lugares, los buses, cómo se negocia. A quien la use en otro país se le explica así. No se recorta
  nada por querer que sirva a todos desde ya.
- **Todo aprende y se guarda en la PC del negocio.** Cuando sea otro rubro, se separa lo que es de todos (cómo se conversa) de lo que es de cada uno (qué vende).
- **También se perfecciona la forma de perfeccionar**: exámenes, simulacros y auditorías cambian con cada caso.

## Misión (propuesta, 21-dic-2026; la aprueba el dueño)

Que ninguna persona interesada en un vehículo se quede sin una respuesta humana, útil y a tiempo, y que cada
conversación avance un paso hacia una visita al patio, sin engañarla y sin cansarla.

**La finalidad se mide**, no se supone. Embudo de cada cliente: *le escribimos → contestó → dijo qué busca → se le propuso
venir → puso día → vino*. Todo cambio del motor se juzga por cuánta gente pasa de un paso al siguiente, y por estos
límites que no se negocian: cero datos inventados, cero preguntas dobles, cero frases repetidas, cero clientes esperando
sin que alguien (Órbita o una persona) les conteste.

## Iniciar conversaciones (pedido del dueño, 21-dic-2026)

El dueño escribe un número, el nombre si lo sabe y, a la derecha, un poco de contexto («por Messenger, el Vitara, tiene
moto para dar»). Órbita arma con eso un primer mensaje **distinto para cada uno**, se lo muestra antes de enviarlo y, con
el piloto automático encendido, sigue la conversación hasta la cita. Mientras más contexto, más particular.

## Cómo responde

1. **Base de conocimiento propia y editable** (una tabla que se puede exportar e importar como CSV), hecha de las
   conversaciones reales: qué pregunta la gente, con qué palabras, y qué se le contesta.
2. **Entiende aunque escriban mal**: reglas (expresiones regulares) más parecido de texto, para faltas de ortografía,
   abreviaturas y frases que no son exactas.
3. **Redacta natural**: varias formas de decir lo mismo, cercano y de «tú», una idea por mensaje y corto, con una pregunta
   al final que haga avanzar la venta. Bien escrito: se copia el ritmo del dueño, no la ortografía. **Sin inventar datos**:
   precios, estados y condiciones salen siempre del catálogo y de las reglas del negocio.
4. **Sabe cuándo callar**:
   - si no tiene una buena respuesta, o la que tiene repite lo ya dicho, no contesta y llama al dueño;
   - cuando el cliente **ya está caliente** (quiere cerrar, negocia el precio, pide la dirección para venir hoy, pregunta por
     papeles), **se apaga sola en ese chat** y avisa al dueño para que intervenga;
   - si el cliente insiste y el dueño no contesta, responde con algo que mantenga la conversación sin prometer nada,
     y vuelve a avisar. Un cliente que escribe dos veces nunca se queda sin respuesta (reglas R9 a R12 del PLAN).
5. **Las plantillas de Messenger** sirven para sacar números. Con el número ya en WhatsApp, la atención es más
   personal y específica, y eso se tiene que notar.

## Cómo mejora con el tiempo

Por etapas, siempre con el dueño en control:

1. **Primeras versiones**: el dueño escribe desde su número personal haciendo de cliente. Órbita contesta desde la
   aplicación y el dueño critica cada respuesta. Se corrige sobre la marcha.
2. **Auditorías periódicas**: «analiza las últimas conversaciones y perfecciona». Se leen los chats nuevos, se sacan
   patrones (cómo preguntan, cómo contesta el dueño, dónde se cayó la venta) y se agregan a la base de conocimiento,
   con pruebas.
3. **Más autonomía** solo cuando los casos conocidos se respondan bien. El interruptor general sigue apagado por
   defecto, y nada sale a un cliente sin la autorización del dueño.

## En producción (dueño, 22-dic-2026)

- **Quién aprueba.** Quien monitorea Órbita revisa lo que ella diría y lo aprueba; sale siempre desde Órbita, una persona por vez.
  Lo dudoso queda para el dueño.
- **Condición para empezar una charla:** tener la respuesta y saber qué decir a lo que el cliente probablemente conteste, siempre
  camino a poner el día (`continuidad.rs`: de cada diez continuaciones, al menos ocho).
- **Relevo.** El dueño atiende un chat, lo deja y el cliente vuelve a escribir. Órbita mira qué pide (`que_relevo` en `flujos.rs`):

  | Qué escribe el cliente | Qué hace Órbita | Cuándo (ajuste de 10 min) |
  |---|---|---|
  | Pregunta por otro carro, pide el catálogo, dice qué busca o cuánto tiene | Contesta y sigue la charla | 3 min |
  | Dónde queda, horario | Contesta e invita a venir | 3 min |
  | Ya viene o ya llegó | Lo espera y avisa enseguida | 3 min |
  | Otro dato del mismo carro, papeles, garantía, forma de pago | Contesta | 10 min |
  | Responde a lo que se le preguntó, o pone día y hora | Anota la visita y el dueño la confirma | 10 min |
  | Vuelve a saludar | Pregunta en qué le ayuda, sin presentarse otra vez | 10 min |
  | Rebaja, oferta, su carro o moto, foto o audio que no se entiende, algo desconocido | Mantiene la charla una vez, sin decidir nada; el aviso al dueño sigue | 30 min |
  | Gracias, «ok», ya no le interesa, avisa después | Nada: no espera respuesta | — |
  | Está molesto | Nada: es de una persona | — |

  Si el dueño vuelve a escribir, Órbita se aparta. Con «Apagadas aquí» no se mete nunca. Cuando ya ayudó, sigue la conversación.
- **Se aprende y se actualiza** con cada conversación. Con los chats reales, en esta PC y en el Colab del dueño (24-dic); al repositorio, solo código y resultados.

## Lo que no cambia

- Contesta con los tiempos de quien escribe: «escribiendo…» según el largo de lo que va a decir, y las fotos seguidas (dueño,
  21-dic-2026). Si le preguntan si es un programa, **nunca dice que es una persona**: avisa para que le conteste una.
- No inventa precios, estados, nombres ni condiciones.
- Al cliente nunca «vendido»: «reservado», similares y el catálogo.
- **Catálogo y fichas, siempre los de AutoPublicador** (dueño, 21-dic-2026). «Catálogo» a secas: el PDF general de
  AutoPublicador, solo carros disponibles y sin la hoja de fotos de cada uno; las motos, solo si las pide. Cuando pregunta
  por uno: la foto con precio con la ficha de pie, las demás fotos y al final la ficha en PDF de ese vehículo, con el
  diseño de AutoPublicador. Órbita nunca dibuja un PDF propio: los toma del último que AutoPublicador tenga al día.
- **De lo general a lo específico** (dueño, 22-dic-2026): primero qué busca, luego cuánto o qué tipo, hasta saber exactamente
  qué vehículo. Entonces va organizado: foto con precio, demás fotos y ficha; después, dónde es y la pregunta.
- **Papeles:** se contesta que están firmados y en el patio, sin hablar de demoras, y se invita a venir. El costo del traspaso,
  solo si lo pregunta o insiste.
- **Dirección y mapa** cuando los pide o al quedar la cita, y siempre que pregunte por quien lo atiende (hasta dos veces).
- **Nunca repetir lo ya dicho en la conversación** (pago, viaje, estado, garantía, visita…). Si pide un segundo vehículo,
  va solo su información: precio, deuda, fotos y ficha. Repetir delata a la máquina.
- Trato de «tú» en todo; nunca prometer lo que no hay (un video que no existe).
- Los datos reales de las conversaciones se analizan en esta PC y no entran al repositorio. La base de conocimiento
  en Git lleva frases de ejemplo anónimas, nunca mensajes de clientes con sus datos.

## Lo que fue cambiando

| Antes | Ahora | Desde |
|---|---|---|
| Trato de «tú» en todo | De **usted** por defecto. Si el cliente tutea, de tú, y no se vuelve atrás | 23-dic |
| Con el cliente decidido se apagaba sola y esperaba al dueño | Sigue atendiendo hasta la cita y le avisa. Él entra cuando quiere, y ella se aparta | 22-dic |
| El dueño confirmaba cada cita | La confirma sola, la recuerda la víspera y ese día, y avisa si ese día no se atiende | 22-dic |
| Al cliente, nunca «vendido» | «Reservado», salvo que el dueño marque en ese carro que se puede decir | 23-dic |
| Nunca prometer un video | Se le dice que sí, se le recuerda al dueño a los veinte minutos, y no se cumple con otra cosa | 23 y 24-dic |
| No se hablaba de dinero ni de cuentas | Pasa la cuenta y lleva reservas, abonos y papeles. Que el pago llegó lo dice siempre el dueño ([TRATOS.md](TRATOS.md)) | 23-dic |
| Un reservado se podía seguir mostrando | No se ofrece ni se comparte: ya no se le vende a nadie más | 24-dic |
| A quien insistía en el precio se le terminaba diciendo el mínimo | Una sola rebaja por chat. Después, «hagamos un valor final acá en el patio» | 24-dic |
| «Ya compró» era un solo motivo, y apartaba para siempre | Quien compró en otro lado no se molesta más. Quien nos compró es cliente: se le puede ofrecer otro | 24-dic |
| A quien se callaba se le insistía hasta tres veces | Dos seguidas como mucho, y ninguna si fuimos nosotros los que volvimos a escribirle | 24-dic |
| Se probaba la frase tal como llegó | La frase y sus parientes: mal escrita, con otras palabras, con «mijo», como sale de un audio | 24-dic |

**Lo que pidió el 24-dic.** Que se perfeccione sola con los chats que llegan, sin dañar lo que ya estaba bien: cada caso aprobado conserva su
prueba. Y que el ejemplo sea él: cada vez que contesta a mano, eso es un caso completo —qué pasaba, qué dijo el cliente y qué le respondió— para
comparar con lo que habría dicho Órbita.

## Base de casos: la memoria del asistente (pedido del dueño, 21-dic-2026)

«Es mejor si tenemos una base de datos y tenemos un motor que actúa y responde en base a esa información y obviamente
está conectado al auto publicador.» Nada de respuestas escritas en el código: el código solo sabe *leer* casos.

**Dónde:** en la misma base de Órbita (PostgreSQL), con respaldo y comprobación como lo demás. Para editar a mano:
exportar e importar en Excel (`.xlsx`); cada importación deja una copia de lo que había.

**Un caso** (una fila):
- `frases`: cómo lo dicen los clientes de verdad, con sus faltas («carros económicos», «tiene algo baratito», «q precio»).
- `intencion` y `momento`: qué quiere y cuándo aplica (primer contacto, vuelve a escribir, ya eligió un vehículo, pide cita…).
- `respuestas`: varias versiones, con huecos que se llenan con datos reales: `{saludo}`, `{presentacion}` (quién atiende,
  una sola vez por conversación), `{asesor}`, `{negocio}`, `{vehiculo}`, `{precio}`, `{opciones}`. Si falta un dato, no se
  usa esa versión.
- `adjunto` (ficha, fotos, catálogo, opciones) y `siguiente` (qué se busca saber después: vehículo → presupuesto → forma de
  pago → si tiene uno para dar → día y hora de la visita).
- `origen` (chat real, auditoría, corrección del dueño), `usos`, `aciertos` y `estado` (activo, a revisar, retirado).

**Motor:** compara el mensaje con las frases (intención + parecido tolerante a faltas). Un caso claro → responde con él y
con datos del catálogo y la cuenta. Sin caso claro → no inventa: llama al dueño y el mensaje queda como **caso por resolver**.

**Cómo crece:** la primera carga sale de los 145 chats reales analizados; cada prueba del dueño, cada auditoría y cada
corrección agrega o ajusta casos. Lo que el dueño contesta a mano en un caso por resolver se propone como caso nuevo.

**Cierre** (como se pensó el 21-dic; desde el 22 sigue sola, ver arriba)**:** cuando el cliente ya está listo para la cita (eligió vehículo, sabe
cómo paga y quiere ir), el chat se apaga solo, se avisa al dueño y él confirma la cita.
