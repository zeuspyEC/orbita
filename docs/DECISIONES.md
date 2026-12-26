# Decisiones

**Guardar antes de confirmar.** WhatsApp borra un mensaje de su cola cuando se le confirma. El conector confirma después de
guardar. Si la base falla, insiste hasta que vuelva: WhatsApp no repite la entrega hasta la próxima reconexión, que puede
tardar horas.

**Todo se puede repetir.** Cada mensaje tiene una identidad única por conversación. Recibir dos veces lo mismo, o importar
otra vez el mismo historial, no cambia nada.

**Una persona, varias direcciones.** WhatsApp identifica a la misma persona por su teléfono o por un código interno. Las dos
son identidades de un solo contacto; sin eso, un cliente aparecería como dos.

**El aviso no lleva contenido.** El tiempo real solo dice qué conversación cambió. La pantalla la pide, y ahí se vuelve a
comprobar el permiso.

**Un latido, no una promesa.** «Conectado» caduca: el conector lo renueva cada 10 segundos. Si se cae sin despedirse, deja
de ser cierto solo.

**Primero lo que ya se tiene.** Al reabrir una conversación se muestra al instante lo que está en memoria y se actualiza por
detrás. Nada queda guardado en el navegador al salir.

**Reglas antes que IA.** Qué pide un cliente se detecta con reglas que se pueden leer y probar. Ante la duda no dicen nada.

**Nada se envía sin que una persona lo encienda.** Todo lo que sale pasa por una sola puerta, con límites y registro.
Responder, lo automático y los envíos a varios nacen apagados, cada uno por separado. Encender lo automático no toca lo que
ya estaba en la bandeja.

**Reglas, no un modelo de lenguaje.** Uno que redacte bien no cabe en una PC modesta, y uno pequeño inventa precios. Las
reglas solo dicen lo que el negocio escribió y lo que hay en el catálogo. Lo que no encaja es para una persona.

**Un modelo de lenguaje, pero solo para las palabras (24-dic; matiza la anterior).** El dueño aprobó entrenar modelos con sus chats reales, en su
Colab. Las reglas siguen decidiendo qué se contesta y de dónde sale cada dato; el modelo solo propone cómo decirlo, y un verificador en Rust descarta
lo que cambie un precio, un vehículo, un día o una promesa. Primero, un banco de frases hecho de antemano, que no gasta memoria ni inventa en
vivo. Uno que redacte en el momento se instala solo si le gana a ese banco y cabe en la PC. Al repositorio van el código y los resultados, nunca los chats.

**Una red pequeña, solo para entender (22-dic).** Donde las reglas no entienden, una red propia de 1,7 MB dice de qué habla el mensaje. No
redacta: lo que se contesta sigue saliendo de las frases del negocio y del catálogo ([RED.md](RED.md)).

**Lo que diga el dueño manda, y manda en los dos lados (24-dic).** Lo que escribe a mano en su catálogo vale más que el nombre oficial. Y lo que
ordena en su chat —reservado, vendido, de vuelta a la venta— queda igual en el catálogo conectado, para que ninguno contradiga al otro.

**Un caso, una prueba.** Cada fallo que se ve con un cliente entra como prueba con frases inventadas antes de corregirse, y ahí se queda. Un cambio
que daña uno solo de los anteriores no se instala, aunque mejore el total.

**Cansar a un cliente cuesta más que perder un mensaje (24-dic).** Ante la duda de si escribirle otra vez, no se le escribe.

**Entender, entre tres (25-dic).** El modelo de significado entrenado en Colab no reemplaza a la red propia: se suma. La red segura manda, y en lo demás votan los
tres. Así lo nuevo entra solo donde lo de antes dudaba. Se lee en Rust, dentro del servidor, porque ocupa poco; Python queda solo en Colab. El modelo entrenado
se guarda en cada PC y nunca en GitHub: aprendió de conversaciones reales, y el repositorio es público.

**El oído, en un programa aparte.** Entender un audio ocupa 1 GB. Dentro del servidor lo ocuparía siempre, y quedarse sin memoria
tumbaría la bandeja. Aparte, se abre cuando hace falta y se cierra después.

**Sin hacerse pasar por una persona.** Si le preguntan si es un programa, no dice que es una persona: avisa para que conteste una. La separación
entre envíos existe para no saturar ni al cliente ni a WhatsApp, y no garantiza nada. Hasta el 21-dic tampoco mostraba «escribiendo…»; el dueño
pidió que sí, el rato que le tomaría a una persona, para que los mensajes no caigan todos de golpe.

**El cielo, en la tarjeta gráfica.** La galaxia son millones de cuentas por cuadro: en la gráfica no le quitan tiempo a la
bandeja; en WebAssembly ocuparían el procesador. Si la gráfica no llega, baja el detalle. Si no hay, queda un fondo fijo. Los
clientes son botones de verdad, no dibujos: se pueden recorrer con el teclado y los lee un lector de pantalla.

**PostgreSQL, no SQLite.** Dos programas escriben a la vez y hace falta avisar de los cambios entre ellos.

**Un hilo para compilar en Windows.** `compilar.sh` usa uno por defecto y se detiene si queda poco disco: en una PC con poca
memoria, varios a la vez llenan el archivo de paginación. Compila siempre con `--workspace`; pedir una pieza con `-p` cambia
las opciones de las dependencias y las recompila.

**La red no manda sobre la regla (25-dic).** Con 386 mensajes reales se miró qué pasa cuando no coinciden: la regla acertó siete veces por cada una de la red. La red contesta donde ninguna regla
dice nada, que es donde más se gana.

**Antes de decir «no lo tengo», se busca otra vez (25-dic).** Negar un vehículo que está en el catálogo pierde una venta. Se busca por marca, por modelo y por cómo suena, y solo entonces se niega.

**Se junta y se descarta, no se manda todo (25-dic).** Marca, color, año y precio se suman entre este mensaje y los anteriores. Si queda uno, se habla de ese; si quedan varios, van esos.

**El oído no escribe en inglés (25-dic).** El modelo sabe 25 idiomas y no deja escoger uno. Cuando un trozo sale con palabras inglesas que en español no existen, se vuelve a escribir sin permitirlas. Medido después con 34 audios: quien quita el inglés es el oído de la 0.2.0; esto no cambió ninguno de los 17 comparados y se queda solo como red de seguridad.
No se prohíben desde el principio: así, lo que ya se oía bien no cambia.

**Lo que no está anotado no se da por bueno (25-dic).** AutoPublicador ya dice los detalles de cada vehículo, si se puede ver y probar y si es solo de contado. Se repite lo anotado, tal cual. Si falta, se dice
que se confirma y se le pregunta al dueño: que un golpe no esté en la lista no quiere decir que no lo tenga.

**Una sola rebaja, y nunca por debajo del mínimo (25-dic, dueño).** Al que pide rebaja se le bajan $200, o lo que haya hasta el mínimo de ese vehículo si es menos. Sin mínimo anotado se mantiene el precio y se le
avisa al dueño. Queda guardada por cliente y por vehículo: si vuelve otro día, se le mantiene. El mínimo es privado: no se le dice al cliente ni sale en ninguna pantalla.

**Si insiste con el último precio, espera al dueño 10 minutos (25-dic, dueño).** Se detiene solo ese chat y se le avisa. Si él escribe, no se mete. Si nadie contestó, dice la frase que él dictó y el chat vuelve a la
normalidad. Son 10 y no 30 porque así lo prefirió: cuando contesta una persona, el 72 % de las veces lo hace antes de 10 minutos y el 82 % antes de 30. Se cambia en los ajustes, de 5 a 120.

**La pausa siempre termina (25-dic).** Escriba el dueño o no. Fuera del horario espera a que abra, y justo antes de enviar comprueba otra vez que nadie haya contestado y que el vehículo siga a la venta.


**Negocia sola hasta el mínimo, por pasos (25-dic, 21:10, dueño; reemplaza lo de «una sola rebaja»).** Cada vez que el cliente insiste en el momento baja un paso ($200, se cambia en las frases). Si pone un precio:
se le acepta cuando alcanza, se parte la diferencia cuando está cerca, y si está por debajo del mínimo se le dice que ese valor no se puede confirmar y decide el dueño. No baja sin mínimo anotado, ni de un precio
que haya puesto una persona en el chat. Volver días después no es otra rebaja: primero se mantiene lo dicho. Cada paso queda en `rebaja_pasos` con el precio publicado, el descuento, en cuánto quedó y el mensaje que
lo motivó. El mínimo sigue siendo privado.

**De noche se contesta y la pausa no espera a que abra (25-dic, 19:55, dueño; corrige lo anterior).** Fuera de horario se da información; no se negocia ni se confirma una visita, y se dice el horario. Si la pausa
por el precio se cumple a las dos de la mañana, se contesta a las dos. Se apaga en Ajustes. Esa misma noche dos de los tres clientes a los que se escribió después de las nueve contestaron en menos de cinco minutos.

**El mismo mensaje no se repite el mismo día (25-dic, dueño).** Otro día sí, si tiene sentido. La ubicación va con la visita: si la piden sin decir día, primero se pregunta el día.

**Una autorización vale para esa persona, no para la cola (25-dic, dueño).** Con lo que sale por iniciativa propia en pausa, se escribe solo a una lista cerrada de clientes aprobados. Antes de cada envío se vuelve a mirar
que la conversación no haya cambiado, que el cliente no esté apartado, que el vehículo siga a la venta y que la pausa siga puesta. Van de uno en uno, cada dos a cuatro minutos y con el tope diario de siempre.
**Tres cobros que no se mezclan (25-dic, 22:20, dueño).** *Comisión:* por vender el vehículo de un cliente se cobra un valor fijo, que se descuenta cuando se vende; al inicio no paga nada. *Diferencia:* lo que un
cliente ofrece encima de su vehículo para llevarse otro es solo de su trato, y lo decide el dueño. *Papeles:* se cobran siempre al adquirir un carro o una moto, salvo que en ese trato vayan incluidos. La comisión y
los papeles se escriben en los ajustes, nunca en el código. Dos de esos valores coincidieron una vez, y tres documentos los contaban distinto.

**Después de una llamada, Órbita sigue (25-dic, 22:36, dueño).** Si una persona habló con el cliente, escribió de cuál vehículo y no le llegó nada, Órbita manda la foto con el precio, las demás fotos y la ficha, repite
el precio que dijo esa persona y pregunta el día. Espera tres minutos por si la persona sigue. La llamada contestada no queda guardada en ninguna parte: se sabe por lo que se escribió después. Por eso exige que se nombre
un solo vehículo disponible y que el cliente no haya escrito, o que se mencione la llamada, o que se le haya dado un precio.

**Quien pide una característica recibe todos los que la cumplan (25-dic, 23:23, dueño).** «En rojo», «1.6», «automático»: van uno o varios, aunque ya se le hayan enviado, porque ahora pregunta otra cosa. Si no hay
ninguno así, se le dice y se le manda lo más parecido, nunca como si fuera lo que pidió. Lo que no se parece en nada no se manda: queda anotado para avisarle. El tipo y el dinero no se cambian por un parecido. Es la
excepción a «el mismo mensaje no se repite el mismo día» y afina el caso 17: el tipo se pregunta cuando no hay ninguno de ese color.

**Lo que Órbita no puede dar se queda en «Ponerme al día» hasta que se atiende (25-dic, 23:50, dueño).** Verlo no es atenderlo: el aviso del teléfono se apaga al abrir el chat, la tarea no. Si el cliente pidió algo que se
manda (un papel, una foto, un video), se quita cuando una persona le manda una imagen, un video o un documento; escribirle «ya se la busco» no basta. Si pidió una respuesta o una llamada, cuando una persona le escribe. Lo
hecho fuera del chat se marca con «Ya lo atendí». Se miran todos los chats, también los que Órbita no contesta. De cada tarea queda con qué mensaje se atendió: de ahí se aprende.
