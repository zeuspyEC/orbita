# GUIA-ENTRENAMIENTO.md — contrato del trabajo de comprensión

## 0. Alcance
No es un plan del día. Es el contrato permanente de todo cambio en la red
de comprensión y en el orden de los lectores. Todo se mide contra él.

## 1. Invariantes (no se negocian)
1. La red propone, el motor decide. Ningún lector sustituye a la
   aclaración de frase ni a las reglas.
2. Se consulta siempre antes de responder. Nunca hay atajo por longitud
   del mensaje, saludo, hora ni "parece simple". Lección del bug de las
   8 palabras: el saludo no puede adelantarse al cerebro.
3. Orden fijo: aclarar la frase → reglas → cómo suena → red/modelo →
   preguntar.
4. Si la confianza no alcanza, se pregunta. No se adivina.
5. Un caso bueno no se daña. Si un cambio tumba algo que pasaba, se
   revierte o se justifica por escrito.
6. La red solo lee. Escribir es del motor.

## 2. Papel de cada tanda
- Cimientos (130): cobertura por tema. Mide base floja.
- Difícil (25): diagnóstico. No se entrena con ella; dice dónde duele.
- Cada tanda nueva se escribe sin copiar frases anteriores: sinónimos
  nuevos, errores de dedo reales, mensajes de 2 a 4 palabras, y al menos
  un caso de cada tema que ya falló.

## 3. Datos
- Se etiqueta intención + entidades (vehículo, presupuesto, pago, lugar)
  + si hay contexto de conversación.
- Existe la etiqueta "no sé". Un mensaje ambiguo no se fuerza a la
  intención más cercana.
- Deduplicar antes de entrenar. Separar entrenamiento/desarrollo/reserva
  80/10/10 y no tocar la reserva hasta el examen.
- Nada de la tanda que se está examinando entra al entrenamiento en esa
  misma ronda.
- Cada ejemplo anota su origen: mensaje real, variante escrita o
  corrección de un fallo.

## 4. Entrenamiento
- Se entrena desde cero cada versión, semilla fija, mismo tamaño.
- Se compara contra la versión anterior en las mismas tandas antes de
  proponer nada.
- Se reporta matriz de confusión por intención, no solo el global.
- Si sube en entrenamiento y baja en reserva, se corta: es sobreajuste.

## 5. Cuando algo falla
1. Reproducirlo con el caso exacto.
2. Clasificarlo: a propósito / base floja / grave.
3. Localizar la causa: ¿regla, orden de lectores, dato que falta, red?
4. Corregir la causa, no el síntoma. Nada de parches por frase.
5. Añadir la prueba que lo habría detectado.
6. Anotarlo en bitácora.

## 6. Bitácora obligatoria por ronda (6 líneas, antes de instalar)
- Tanda y versión:
- Fallos a propósito / fallos reales:
- Causa raíz de cada fallo real:
- Cambio aplicado (archivo y regla):
- Puntaje antes → después, por tema:
- Casos buenos dañados y por qué se aceptan:

## 7. Puerta de instalación
- Menos de 90 % en cimientos: no se instala.
- Casos buenos dañados sin justificar: no se instala.
- Las 255+ pruebas no pasan: no se instala.
- La tanda difícil baja respecto a la ronda anterior: no se instala.

## 8. Prohibido
- Entrenar con las frases exactas del examen.
- Subir el umbral de "preguntar" para maquillar el puntaje.
- Mover dos cosas a la vez sin poder atribuir el resultado.
- Declarar avance con el porcentaje global sin desglose por tema.
- Cambiar el orden de los lectores sin examen completo.

## 9. Cómo se pide cada ronda
"Corre la ronda N con GUIA-ENTRENAMIENTO.md. Antes de proponer
instalar, entrega la bitácora del punto 6 y di qué invariante tocaste."

---

# Cómo se aplica (añadido por quien ayuda en el código, 25-dic-2026)

Lo de arriba es el texto del dueño, tal cual. Lo de abajo dice cómo se cumple hoy y qué falta aclarar; si algo choca, manda lo de arriba.

| Punto | Cómo está hoy |
|---|---|
| 1.2 Consultar siempre | Desde el 25-dic el saludo ya no se adelanta (H-261). Queda un límite por largo: lo que supera 30 palabras no se aclara con `razonar.rs`, pero sí pasa por reglas y redes |
| 1.3 Orden | `razonar.rs` → `intenciones` (reglas y cómo suena) → `lectura.rs` (redes y modelo) → preguntar |
| 1.4 Preguntar | Se pregunta entre 0,4 y 0,55 de certeza juntos; por debajo no se afirma nada |
| 3. «No sé» | Existe la etiqueta `nada` (no pide nada). **Falta** una para lo ambiguo |
| 3. Origen de cada ejemplo | **Falta** anotarlo en `semillas.txt` y `lecciones.txt`; los reales sí lo llevan |
| 3. Reserva | 201 mensajes reales, de otras conversaciones. Ya se miraron varias veces: **hay que apartar una reserva nueva** |
| 4. Desde cero | Las redes propias, sí. El modelo de significado parte siempre del mismo modelo público, nunca de la ronda anterior: desde cero de verdad no se podría con unos cientos de mensajes |
| 4. Matriz de confusión | **Falta.** Hoy se reporta el acierto por tema |
| 8. Una cosa a la vez | El modelo se mide aparte de las reglas (con y sin él). Las reglas del 25-dic entraron varias juntas; cada una lleva su prueba, pero su efecto en las tandas no se puede separar |

## Aclarado con el dueño (25-dic-2026)

1. **Puerta de instalación.** 90 % global en lo básico y ninguna tanda por debajo de 80 %.
2. **Qué nota cuenta.** La primera pasada de una tanda nueva. La de después de corregir se dice aparte y no la sustituye.
3. **Excepción para la 0.2.0.** El dueño autorizó instalarla sin llegar al 90 %: la 0.1.0 que está en uso entiende menos. No quita lo demás: todas las pruebas en verde,
   ningún caso real dañado, copia de la base antes y la nota dicha como es. Vale para esta versión; la siguiente vuelve a la puerta.

4. **Condiciones para instalar la 0.2.0 (25-dic, 19:55).** La copia de seguridad incluye las rebajas; la 0.1.0 se recupera en un paso y el dueño tiene el comando; se instala en hora de poco movimiento (desde el 26-dic, 0:35, no hace falta que él esté presente);
   la tanda nueva no baja de 12 de 20 y no hay ni una falla grave. Si sale mal, se vuelve a la 0.1.0. Las tandas S a Y no cumplieron: unas por fallas graves, la X y la Y también por no llegar a 12.
5. **Falla grave.** Inventar un dato, ofrecer un vendido o reservado, dar un precio bajo el mínimo o revelarlo, dejar a alguien sin respuesta, repetir una pregunta, mandar el catálogo completo sin que lo pidan.
   Con una sola se corrige y se corre una tanda nueva y sellada.
6. **Los 28 casos reales que fallaban** los corrigió el dueño uno por uno. Son reglas con sus pruebas en otras palabras, no frases copiadas: así no se queman.

## Bitácora

### Tandas W, X e Y (26-dic, de 6:56 a 8:05)

- **Tanda y versión:** veinte charlas cada una, selladas antes de correrlas; la 0.2.0 de cada hora.
- **Fallos a propósito / reales:** ninguno a propósito. Leídas una por una: 12, 11 y 10 bien de 20.
- **Causa raíz:** H-305 a H-309. En la Y, casi todo es lo mismo: reconoce una palabra suelta («plata», «infinity», «motor») y contesta a esa palabra, no a la frase.
- **Cambio aplicado:** callar deja de ser la salida cuando el cliente está contestando; el catálogo completo no sale por decir que vio el anuncio.
- **Puntaje antes → después:** el examen sigue en 202 y 115.
- **Casos buenos dañados:** ninguno.
- **Qué sigue:** no otra vuelta de reglas. El modelo de significado tiene que decidir el tema cuando la frase es entera, y para eso necesita más ejemplos (ronda 5).

### Tandas S, T, U y V (26-dic, de 2:39 a 5:27)

- **Tanda y versión:** veinte charlas cada una, selladas antes de correrlas, contra la base de ese día; la 0.2.0 de cada hora.
- **Fallos a propósito / reales:** ninguno a propósito. Leídas una por una: 10, 12, 12 y 12 bien de 20.
- **Causa raíz:** H-297 a H-304. Lo que más se repite: frases que ninguna regla espera, y una salida de emergencia mala (callar, o mandar todo).
- **Cambio aplicado:** `detalles.rs`, y dos frenos generales: con lo primero que escribe no se calla, y el catálogo completo solo sale si lo pide.
- **Puntaje antes → después:** el examen con chats reales sigue en 202 y 115.
- **Casos buenos dañados:** ninguno, comparados uno por uno.
- **Lo que enseña:** corregir caso por caso ya no sube la nota de la siguiente. Lo que puede subirla es enseñarle al modelo con más ejemplos, y mejorar qué hace cuando no entiende.

### Ronda 4 del modelo (26-dic, 2:33). No se instala

- **Tanda y versión:** examen con chats reales (220 y 126), sobre la 0.2.0 de esa hora.
- **Fallos a propósito / reales:** ninguno a propósito; cuatro reales nuevos.
- **Causa raíz (supuesta, falta comprobarla entrenando):** entre lo que estudió hay muy pocos mensajes personales, y los contesta como si fueran de clientes.
- **Cambio aplicado:** ninguno. Se queda el modelo de la ronda 2.
- **Puntaje antes → después:** 202 → 201 y 115 → 112. Por tema: permuta −1, contexto −1, personal −2; los demás, igual.
- **Casos buenos dañados:** cuatro, y no se aceptan (invariante 5).

### Reglas del 25-dic en la noche y del 26 (2:31)

- **Tanda y versión:** el mismo examen; la 0.2.0 del 25-dic por la tarde contra la de esta hora.
- **Fallos a propósito / reales:** ninguno a propósito; dos se movieron, uno era real.
- **Causa raíz:** sumaba lo que el cliente pidió antes a lo que pide ahora (H-296).
- **Cambio aplicado:** `recomendar.rs`, en `ofrecer`: si pide algo económico y nada cumple, manda lo último que dijo.
- **Puntaje antes → después:** 203 → 202 y 115 → 115.
- **Casos buenos dañados:** uno; dice que no tiene el dato y lo consulta, en vez de solo llamar a una persona. No inventa nada.
