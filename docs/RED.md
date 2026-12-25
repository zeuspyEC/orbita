# La red neuronal que entiende mensajes

`crates/red`, en Rust puro, sin librerías de inteligencia artificial. Pesa 1,7 MB, aprende en unos 15 segundos y contesta en menos de un
milisegundo.

## Qué hace

Las reglas entienden lo que está escrito como se espera. La red lee pedazos de palabras, así que «Ola ya listo enbiemelas» se parece a
«hola qué tal, listo, envíemelas» aunque casi ninguna palabra sea igual. Se la consulta **al final**, cuando ni las reglas, ni la base de
casos, ni el contexto entendieron:

| Certeza | Qué se hace |
|---|---|
| 0,8 o más | Se contesta como si lo hubieran entendido las reglas |
| 0,5 a 0,8 | Se le pregunta con naturalidad: «¿Te paso las fotos?» |
| menos | No se adivina: lo ve una persona |

## De dónde aprende

- **De fábrica** (`semillas.txt`): mil frases escritas a mano de cómo pide las cosas la gente que compra carros usados, por tema. Ninguna es
  un mensaje de un cliente. Cada una se multiplica con otros modelos, precios y días, y con las faltas que se cometen en el teléfono.
- **En cada negocio**: sus propias conversaciones, en esa PC. No entran al repositorio; solo salen si el dueño decide entrenar en su propio Colab.

## Por qué no un modelo ya hecho

Medidos el 22-dic-2026 con 140 mensajes reales que las reglas no entendían, todos entrenados con las mismas frases:

| Modelo | Tamaño | Entiende | Acierta con certeza 0,9 |
|---|---:|---:|---:|
| Vectores fijos `potion-multilingual-128M` | 512 MB | 63 % | 63 % |
| Transformador `multilingual-e5-small` (8 bits) | 118 MB | 59 % | 71 % |
| Letras con regresión logística | 26 MB | 74 % | 95 % |
| **Esta red** | **1,7 MB** | **81 %** | **100 % (51 de 51)** |

El examen favorece un poco a la red: quien escribió las frases había leído esos mensajes. Quitando los que se parecen a alguna frase quedan
96, y entiende 71 (74 %); con certeza de 0,8 o más acierta 34 de 35. El número que vale es el de cada día, con mensajes nuevos: lo lleva el
cerebro.

## Las lecciones (24-dic-2026)

El dueño pidió que se le enseñara como lo hace un maestro: ejemplos difíciles y muchas formas de decir lo mismo. Se escribieron 852 frases más
(`lecciones.txt`), en 48 temas, ocho de ellos nuevos: está trabajando, se le borraron los mensajes, va a mirar, ya viene, en qué terminal está, pide
consejo, ve un golpe, quiere verlo por dentro. Cada una se estudia además dicha de ocho formas (`src/variaciones.rs`): mal escrita, llamando «mijo» o
«veci», con saludo, con rodeos, con otras palabras, de tú o de usted, sin signos y como sale de un audio.

Antes de escribirlas se apartó un **examen ciego** de 199 mensajes que nunca se estudian. Contando lo que de verdad hace (con menos de 0,5 de certeza no
contesta):

| | Mensajes reales difíciles, con la charla que no pide nada (198) | Examen ciego (199) |
|---|---:|---:|
| La red de siempre | 95 bien, 21 mal | 88 bien, 23 mal |
| **Las dos juntas** | **97 bien, 25 mal** | **104 bien, 25 mal** |

En los que quedan no contesta: no adivina. Y entre 0,5 y 0,8 no afirma, pregunta («¿te paso las fotos?»).

Una sola red con todo aprendía lo nuevo (en el examen ciego, su primera opción pasó de 59 % a 74 %) y olvidaba algo de lo de antes (de 45 a 42 de los 61
mensajes reales de la mitad de examen). Por eso conviven: **manda la de siempre, y la de las lecciones solo entra donde
aquella no entiende**, con 0,7 de certeza o más. Así aprender algo nuevo no daña lo que ya se hacía bien.

**Tercera entrega, la misma tarde.** La cuarta tanda del simulacro mostró que lo raro no se arregla caso por caso: a «¿qué tengo que llevar?» se le mandaba el catálogo. Se
escribieron 266 frases más, en 21 temas que casi nadie pregunta (parqueadero, metro, transferencia, factura, el número del dueño, cuánto demora el traspaso…), y se apartaron otras 51.
De las apartadas reconoce sola 22 (43 %); por eso cada tema tiene además sus palabras clave (`otros_temas.rs`), y la red entra solo cuando nada más lo entendió. Antes de usarla se midió si
confundiría lo de siempre: en 804 mensajes de un negocio de verdad se llevaría tres, y uno de esos con razón. En el examen ciego de antes, las dos redes juntas pasan de 104 a 109 aciertos.

Lo que falta, dicho claro: con mensajes que nunca vio, la red sola acierta algo más de la mitad. El resto lo resuelven las reglas y el contexto, o lo ve una
persona. Sube con cada lección y con cada conversación real.

## Los datos para los modelos que vienen (24-dic-2026)

`orbita-dataset` lee la base y arma dos juegos, en una carpeta privada fuera del repositorio; si la carpeta está dentro de uno, se niega.

- **`redactar`**, para aprender cómo habla el dueño: solo lo que escribió desde su teléfono cuenta como ejemplo. Lo escrito a mano desde Órbita va
  marcado aparte. Se reparte por charla: una está entera en estudio o entera en examen.
- **`entender`**, para aprender qué pide el cliente: además, ningún mensaje de los exámenes ya hechos se estudia, sea de la charla que sea.

Las charlas son reales y completas; solo se tapan teléfonos, cuentas, placas y enlaces, para que un modelo no se los diga a otro cliente. Lo que alguien
haya escrito con su nombre sigue ahí: por eso el dataset nunca entra al repositorio.

```bash
bash compilar.sh run -p orbita-dataset -- CARPETA --nunca EXAMEN.json
```

### El cuaderno de Colab

`entrenamiento/entender.ipynb` ajusta un modelo de significado (`multilingual-e5-small`) y devuelve el modelo en 8 bits y sus notas. Lo escribe
`cuaderno.py`; `empacar_entender.py` arma el zip que se le sube, con 386 mensajes reales para estudiar y 201 para examinar, de charlas distintas.
Compara entrenar con y sin los mensajes reales, tres veces cada uno, y dice también cuánto sacaría **quien contesta siempre el mismo tema sin leer**: 25 %
en los reales y 46 % en los difíciles. Una nota que no supere eso con holgura no vale.

Ensayado entero en esta PC con un modelo diminuto, que solo prueba que el cuaderno funciona. El entrenamiento de verdad está por hacerse.

## Cómo aprende en cada negocio

De madrugada, en esa PC y con la prioridad más baja. Los mensajes de aquí se reparten en tres partes: cada una la contesta una red que estudió
solo las otras dos. Si así entiende más que la de fábrica, y no se equivoca más cuando está segura, se entrena una con todo y esa manda.
Compararla con la que está en uso no serviría: esa ya estudió esos mensajes y los acierta de memoria (H-145).

## Para volver a medir

```bash
cargo run -p orbita-red --example entrenar -- --examen examen.json --ver
cargo run -p orbita-red --example entrenar -- --guardar crates/red/base.red
```

El examen es una lista de `{"t": mensaje, "e": [temas que valen], "a": si las reglas no lo entendían}`. Es privado: no va al repositorio.
