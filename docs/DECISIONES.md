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

**El oído, en un programa aparte.** Entender un audio ocupa 1 GB. Dentro del servidor lo ocuparía siempre, y quedarse sin memoria
tumbaría la bandeja. Aparte, se abre cuando hace falta y se cierra después.

**Sin hacerse pasar por una persona.** Lo automático no finge que escribe ni inventa pausas. La separación entre envíos existe
para no saturar ni al cliente ni a WhatsApp, y no garantiza nada.

**El cielo, en la tarjeta gráfica.** La galaxia son millones de cuentas por cuadro: en la gráfica no le quitan tiempo a la
bandeja; en WebAssembly ocuparían el procesador. Si la gráfica no llega, baja el detalle. Si no hay, queda un fondo fijo. Los
clientes son botones de verdad, no dibujos: se pueden recorrer con el teclado y los lee un lector de pantalla.

**PostgreSQL, no SQLite.** Dos programas escriben a la vez y hace falta avisar de los cambios entre ellos.

**Un hilo para compilar en Windows.** `compilar.sh` usa uno por defecto y se detiene si queda poco disco: en una PC con poca
memoria, varios a la vez llenan el archivo de paginación. Compila siempre con `--workspace`; pedir una pieza con `-p` cambia
las opciones de las dependencias y las recompila.
