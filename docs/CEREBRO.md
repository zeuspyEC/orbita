# El cerebro

Lo que hace que Órbita no dependa de que alguien la mire. Corre dentro del servidor, en esa PC, desde que se enciende: no hay que abrir nada.

| Cuándo | Qué hace |
|---|---|
| Cada 45 segundos | Si un cliente preguntó algo que no sabe, se lo pregunta al dueño en su propio WhatsApp. Él contesta citando el mensaje, o directamente al cliente; Órbita lo dice y lo recuerda para la próxima |
| Cada 45 segundos | Repasa lo que contestó y lo que no: no entendió, calló teniendo qué decir, tardó, lo completó una persona, el cliente reclamó |
| Cada 45 segundos | Lee lo que el dueño le dice en su propio chat, escrito o en un audio, y le confirma ahí lo que entendió (ver abajo) |
| Todo el día | Cumple lo que el dueño prometió («ya le mando las fotos») si pasan unos segundos y no lo hizo |
| Cada 45 segundos | Si el dueño contesta a mano un dato de un vehículo que el catálogo no trae («¿tiene aire?» → «No tiene»), lo guarda para el siguiente que lo pregunte. Al encender repasa los últimos dos meses |
| Todo el día | Aprende cómo escribe la gente una palabra cuando dos clientes distintos la escriben igual |
| Cada 45 segundos | Si prometió por el dueño un video o una llamada y a los 20 minutos él no lo ha hecho, se lo reclama en su chat, una vez |
| A la hora de abrir | Retoma a quien se quedó sin respuesta en la noche, de uno en uno |
| 2:30 de la madrugada | Mide el día anterior y estudia los chats ([la red](RED.md)), en otro programa y con la prioridad más baja |
| Cada cinco días | Se pone una nota de 0 a 100: si contestó sola, a tiempo, entendiendo, sin que la completaran y si le siguieron conversando, al lado de los cinco días de antes. Escribe la lista de lo que falló y se lo cuenta al dueño en su chat, a la hora de abrir |

Entre las 22:00 y las 7:00 no escribe por iniciativa propia.

## Lo que se le puede decir en el chat propio

El chat propio es el marcado como «mi chat de prueba». No hay palabras fijas:

| Se le dice | Qué hace |
|---|---|
| «Hoy no se atiende porque tenemos un programa, mañana sí» | No agenda a nadie ese día, avisa a quien tenía visita y le propone otro, y a quien pregunta le da ese motivo |
| «Mañana atendemos hasta las 2» | Ese día recibe hasta esa hora |
| «Se vendió el Sail», «me reservaron el Corsa», «se cayó la venta del Sail» | Deja de ofrecerlo, o lo vuelve a ofrecer. En el catálogo conectado queda igual |
| «Ana depositó los 200», «Ana me dio 400 en efectivo», «el comprobante de Ana no sirve» | Lleva la cuenta de esa venta y le confirma al cliente ([reservas y pagos](TRATOS.md)) |
| «Del Sail di que se vendió», «del Sail di solo que está reservado» | Qué se les dice a los clientes de ese carro. De fábrica, «reservado». Marca también su casillero en el catálogo conectado |
| Citar una pregunta que ella hizo y contestarla | Se lo dice al cliente y lo recuerda para la próxima |

Si hay dos carros con ese nombre, pregunta cuál. Los días también se cambian en **Citas y avance**.

## Verlo

- En la pantalla: **Citas y avance → Qué aprende**.
- Con doble clic: `cerebro.cmd`, en la carpeta del proyecto. Muestra cómo va hoy y deja pedirle que estudie en ese momento. No envía nada.
- En archivos: `%LOCALAPPDATA%\Orbita\cerebro`. `dias.jsonl` tiene un renglón por día y `informe-AAAA-MM-DD.txt` lo mismo en palabras.
  `medicion-AAAA-MM-DD.txt` es la de cada cinco días, con lo que hay que corregir uno por uno; `mediciones.jsonl` las acumula.

## Qué mide

Contestó sola, en cuánto tiempo, y cuántos siguieron conversando después: es lo que dice si contestó *bien*. Al lado, lo mismo de lo que
contestó una persona. Las visitas acordadas y las que se cumplieron son la meta.

## En otro negocio

Nada del negocio está en el programa. Para otro patio de vehículos hace falta:

1. Instalar Órbita y crear su cuenta: nombre del negocio y de quien atiende.
2. Cargar sus vehículos, a mano o desde su sistema (**Vehículos**).
3. Revisar las frases (**Respuestas automáticas → Cómo habla**), la dirección, el horario y las reglas.
4. Vincular su WhatsApp.

Desde ese momento sabe lo que sabe de fábrica: mil frases escritas a mano de cómo se compra un carro usado. Lo demás lo aprende de los chats de
ese negocio, en esa PC. Para otro rubro habría que escribir sus frases en `crates/red/semillas.txt` y sus reglas en `crates/intenciones`.

## Qué enfría a la gente (24-dic-2026)

A un cliente se le preguntó cuatro veces cuánto dinero tenía, nunca lo dijo y se fue. Al medirlo en 530 respuestas de ese negocio se vio que no era solo él:

| Con qué terminó lo que se le dijo | Veces | Siguió con algo más que un «ok» |
|---|---|---|
| Un dato, y ya | 228 | 85 % |
| Lo invitó a venir, sin preguntar nada | 18 | 83 % |
| Solo fotos o el catálogo | 103 | 76 % |
| Le preguntó el día | 14 | 64 % |
| «Cualquier cosa me escribes» | 15 | 53 % |
| Otra pregunta | 68 | 52 % |
| **Le preguntó cuánto tiene** | 33 | **48 %** |
| **Le preguntó cuál le gusta** | 51 | **37 %** |

No prueba que la pregunta sea la causa: a quien se le da un dato, casi siempre venía preguntando. Pero sirve para escoger. Cada madrugada (`jugadas.rs`) se vuelve a contar con las
charlas de ese negocio, se guarda, y desde ese día decide si después de enseñar un carro conviene invitarlo o preguntarle cuánto tiene. Lo que se ha probado poco también tiene su
oportunidad. En el informe del dueño sale en una línea: qué los mantiene conversando y qué los enfría.
