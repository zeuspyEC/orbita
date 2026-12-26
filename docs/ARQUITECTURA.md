# Arquitectura

```
WhatsApp ⇄ conector ⇄ PostgreSQL ⇄ servidor ⇄ interfaz (Chrome o teléfono)
```

Dos programas que solo se hablan a través de la base. Reiniciar el servidor no corta WhatsApp, y si el conector se cae, la
bandeja sigue abierta y lo dice. Un tercero, `orbita`, los enciende, los repone si se caen y los cierra en orden; y `orbita-voz` se abre solo
mientras hay audios que oír.

## Cuando entra un mensaje

1. El conector lo recibe y lo traduce al modelo común (`crates/whatsapp`).
2. Lo guarda en una transacción (`crates/datos/src/mensajes.rs`). Si ya estaba, no cambia nada.
3. Solo entonces lo confirma a WhatsApp. Si la base no responde, insiste.
4. PostgreSQL avisa de qué conversación cambió, sin su contenido. El servidor lo pasa a las pantallas con permiso para verla.

## Cuando alguien responde

1. La pantalla manda el texto con una clave propia: pulsar dos veces, o reintentar, no lo duplica.
2. `crates/datos/src/envios.rs`, la única puerta de salida, comprueba que la conexión permita responder (apagado de fábrica, lo
   enciende el dueño), que sea una conversación individual y que el cliente haya escrito antes. Queda en la cola y en la auditoría.
3. El conector lo envía, con pausa entre mensajes y un máximo de 20 por minuto, y espera la respuesta de WhatsApp.
4. Si WhatsApp no contesta, se repite con el mismo identificador. A los tres intentos, o a los 10 minutos, se marca como no
   enviado y la pantalla ofrece repetirlo.

## Cuando responde sola

1. Cada dos segundos, `crates/datos/src/flujos.rs` busca conversaciones cuyo último mensaje es del cliente, reciente y
   posterior al encendido, y espera por si sigue escribiendo.
   Antes de las reglas, el mensaje se aclara con lo que se venía hablando: `razonar.rs` lee los conectores (sino, en vez de, porque, aunque, ni) y `pistas.rs` junta señas —marca, color, año,
   precio— para saber de cuál vehículo habla. Lo aclarado es lo que leen todos los demás.
2. `crates/servidor/src/flujos.rs` decide con las reglas, las respuestas guardadas y el catálogo. Ante la duda no contesta:
   anota por qué y pide ayuda.
3. La decisión y el envío se guardan juntos, con una sola decisión por mensaje: caerse a la mitad no repite nada.
4. El conector usa una cola aparte. Justo antes de enviar vuelve a comprobar que siga encendido, que nadie haya contestado y
   que no esté ignorado, y deja segundos entre un envío y otro.

«Escribir a varios» usa la misma cola, de uno en uno y con un tope diario.

## Lo que hace sin que nadie escriba

`crates/servidor/src/seguimiento.rs` decide a quién volver a escribirle, y `cerebro.rs` pregunta al dueño lo que no sabe, cumple lo que prometió,
mide el día y estudia de madrugada. Los dos comparten un solo turno por número. Más en [seguimiento](SEGUIMIENTO.md) y [el cerebro](CEREBRO.md).

## El catálogo conectado

Cada treinta segundos se pregunta si algo cambió, y solo entonces se lee. De vuelta se escribe una sola cosa: el estado de un vehículo que se
reservó, se vendió o volvió a la venta, con la edición que se leyó para no pisar a nadie (`catalogo.rs`). El PDF general se trae apenas cambia, y
no se manda uno que enseñe un carro que ya no está o un precio que subió (`pdf.rs`).

## Cuando quieren pagar

1. Antes de decidir, las fotos nuevas de ese chat se leen con el lector de Windows, en esta PC (`crates/vista`).
2. `crates/servidor/src/tratos.rs` decide qué se dice; `crates/datos/src/tratos.rs` mueve el trato en la misma transacción que la respuesta. Si
   otro cliente apartó el vehículo mientras tanto, no se guarda nada y se decide de nuevo.
3. Solo una orden del dueño, en su propio chat, da un pago por recibido. Más en [reservas y pagos](TRATOS.md).

## Cuando mandan una nota de voz

1. El conector guarda el audio, como cualquier archivo. El original no se toca.
2. El servidor enciende `orbita-voz` (`crates/voz`), le pasa los audios de uno en uno, y lo cierra tras 90 segundos sin nada
   que oír: así devuelve la memoria. Si se cae, la bandeja sigue.
3. Con el texto se guarda su certeza, de 0 a 100. Desde 90 vale como si el cliente lo hubiera escrito; por debajo se enseña
   como dudoso y lo atiende una persona.
4. Lo automático espera a que se escuche antes de decidir.

El modelo se descarga una vez, desde la pantalla, y solo se acepta si su huella es la esperada. Cómo se eligió: [VOZ.md](VOZ.md).

## Datos

| Tabla | Qué guarda |
|---|---|
| `empresas`, `usuarios`, `sesiones` | Quién entra. La contraseña, con Argon2; de la sesión, solo su huella |
| `conexiones` | Cada cuenta de cada red, su último latido y si puede responder |
| `contactos`, `identidades` | Una persona y sus direcciones en cada red |
| `conversaciones`, `mensajes`, `archivos` | La bandeja |
| `flujos`, `reglas`, `decisiones` | Cómo trabaja lo automático, qué contesta y qué hizo con cada mensaje |
| `campanas`, `campana_destinos`, `toques` | A quién se le escribe, cuándo, con qué motivo, y por qué se saltó a alguien |
| `vehiculos`, `catalogos`, `faltas_catalogo` | El catálogo, de dónde viene, y las veces que lo pidieron y no se pudo mandar |
| `citas`, `dias_especiales` | Las visitas acordadas y los días en que no se atiende |
| `tratos`, `trato_pagos`, `trato_movimientos` | Reservas, pagos y todo lo que le pasó a cada venta |
| `saberes`, `preguntas`, `lo_dicho` | Lo que el dueño ha contado, lo que se le preguntó y lo que ya se le leyó |
| `casos`, `palabras`, `modelos`, `fallos` | Lo aprendido de los chats y dónde se falló |
| `pedidos`, `perfiles` | Qué busca cada cliente, para avisarle cuando llegue |
| `frases`, `respuestas` | Cómo habla el negocio |
| `tareas` | La cola de salida |
| `auditoria` | Quién hizo qué. La base no deja modificarla |

Cada consulta filtra por empresa.

## Copias de seguridad

Con `ORBITA_COPIAS`, el servidor hace una al día y conserva 7. `migrar` hace siempre una antes de cambiar las tablas. Cada copia
es una carpeta con un archivo por tabla y la huella de cada uno; se toma sin detener nada y se comprueba al terminar.

```bash
orbita-servidor respaldar <carpeta>      orbita-servidor comprobar <copia>      orbita-servidor restaurar <copia>
```

`restaurar` solo acepta una base vacía. **Las copias contienen conversaciones reales y no van cifradas:** guárdalas donde
guardarías la base. La sesión de WhatsApp no entra en ellas: restaurar una sesión vieja rompe el cifrado, así que en un equipo
nuevo se vuelve a vincular. Para resistir un disco roto hay que llevar las copias a otro disco.

Las copias llevan la base entera, pero **no** la carpeta de fotos, audios y documentos, que puede ocupar varios GB: si importa, se copia aparte.
