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
Dice también cuánto sacaría **quien contesta siempre el mismo tema sin leer**: 25 % en los reales y 46 % en los difíciles. Una nota que no supere eso con
holgura no vale.

## Tres lectores juntos (25-dic-2026)

Se entrenó de verdad en Colab, con una GPU T4 y los chats reales. Dos rondas.

**Lo que enseñan los chats reales.** La misma receta, tres veces con ellos y tres sin ellos (primera opción acertada, promedio):

| | 201 mensajes reales que nunca vio | 199 difíciles que nunca vio |
|---|---:|---:|
| Solo con las frases escritas a mano | 56,0 % | 59,5 % |
| **Con 386 mensajes reales además** | **67,5 %** | **61,6 %** |

**Estudiar más no lo mejora.** Con 6, 12 y 24 vueltas acierta 71,2 %, 70,7 % y 71,0 % de los mensajes de estudio, contestados por modelos que no los habían
visto, y con más vueltas se cree seguro de lo que no sabe. El límite son los ejemplos, no el tiempo.

**Solo, pierde contra la red de siempre; juntos, ganan los dos.** Se equivocan en cosas distintas: las redes miran cómo está escrito, el modelo, qué significa.
La red de siempre manda si está segura (0,8). Si no, se promedian los tres, con el modelo pesando doble; se afirma desde 0,55 y se pregunta desde 0,4.
Todo eso se eligió con los mensajes de estudio:

| 386 mensajes de estudio | Afirma bien | Afirma mal | Afirma o pregunta bien | Afirma o pregunta mal |
|---|---:|---:|---:|---:|
| Las dos redes de hoy | 136 | 6 | 209 | 34 |
| **Con el modelo de significado** | **174** | 7 | **216** | **14** |

Y en los exámenes, que se miraron después de escoger cuánto pesa cada uno, primera opción acertada:

| | Las dos redes | El modelo solo | **Los tres** |
|---|---:|---:|---:|
| Mensajes reales (201) | 155 | 129 | **163** |
| Difíciles (199) | 123 | 124 | **158** |
| Temas que casi nadie pregunta (51) | 6 | 22 | **19** |

Que mande la red segura, y preguntar desde 0,4 y no desde 0,35, se decidió después de ver fallar tres casos del examen de Órbita completa; los números para
escogerlo salieron otra vez de los mensajes de estudio. Lo que cambia en Órbita completa está en [RESULTADOS.md](RESULTADOS.md): menos que aquí, porque las
reglas ya resuelven lo común.

**En la PC** lo lee `crates/significado`, en Rust y sin Python: parte las palabras y corre el modelo con `rten`. `entrenamiento/preparar.py` le quita las piezas de
otros alfabetos (de 250.002 quedan 90.281) y pasa de 113 a 54 MB. Un mensaje, unas 30 milésimas con la PC ocupada, y se lee una sola vez. Vive en
`cerebro/significado`, al lado de los archivos. **No está en el repositorio porque aprendió de chats reales.** Si falta o falla, se lee con las redes de siempre.

**Lo que no hace bien todavía.** Préstamos, pagos atrasados y otras cosas que debe ver una persona: solo hay ocho ejemplos reales. El modelo empieza a
reconocerlos, pero sin la certeza necesaria. Es lo primero que hay que enseñarle en la ronda siguiente.

### Una ronda nueva, cuando haya más chats

1. `orbita-dataset` y `empacar_entender.py` arman `entender.zip`. Las conversaciones de examen siguen siendo las mismas: ninguna se estudia.
2. En Colab, `entender.ipynb` con GPU T4. Devuelve `entender-listo.zip`.
3. `preparar.py entender-listo.zip CARPETA`, fuera del repositorio.
4. Órbita con `ORBITA_SIGNIFICADO=CARPETA` contra una copia de la base: el examen real y el simulacro, comparados caso por caso.
5. Solo si no daña ninguno, la carpeta pasa a `cerebro/significado`.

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
