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
- **En cada negocio**: sus propias conversaciones, en esa PC. Eso no sale de ahí ni entra al repositorio.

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
