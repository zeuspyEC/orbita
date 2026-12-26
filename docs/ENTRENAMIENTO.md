# Informe del entrenamiento

Cómo se le enseñó a Órbita a entender lo que pide un cliente: con qué datos, qué se probó, qué salió y qué falta. Está escrito para que otra persona, u otra
inteligencia artificial, pueda seguir desde aquí sin haber estado. Los chats y el modelo **no están en el repositorio**: son privados.

Rondas hechas: tres, el 25-dic-2026: la 1 y la 2 en la mañana, la 4 en la tarde. La 3 no se corrió: la 4 la reemplaza, con más mensajes.

## 1. El problema

Órbita decide con reglas, y las reglas aciertan cuando el mensaje se parece a uno que ya conocen. En un examen con chats reales hace lo correcto en 9 de cada 10
momentos; conversando de corrido con clientes nuevos, el 24-dic acertaba en la mitad. Lo que más fallaba era **entender**, no redactar.

Por eso el modelo hace una sola cosa: leer un mensaje y decir de qué tema es (hay 69: precio, fotos, cambio, visita, crédito…). **No decide qué hacer, no escribe
la respuesta y no aporta ningún dato.** Precios, deudas y estado de cada vehículo salen siempre del catálogo.

```
mensaje → ENTENDER (reglas, dos redes propias y este modelo) → DECIDIR (reglas) → ESCRIBIR (frases del dueño) → REVISAR → enviar
```

## 2. Con qué se entrenó

| Qué | Cantidad | De dónde |
|---|---:|---|
| Frases escritas a mano, por tema | las de `semillas.txt` y `lecciones.txt` | `crates/red`, inventadas |
| Mensajes reales para estudiar | 386; 517 en la ronda 4 | Chats del negocio, anotados a mano |
| Mensajes reales para examinar | 201 | Otras conversaciones |
| Difíciles, inventados, que nunca se estudian | 199 y 51 | `examen-ciego.txt`, `examen-ciego-2.txt` |

**El reparto es por conversación, no por mensaje:** ninguna charla está a la vez en el estudio y en el examen. Si un mensaje del examen coincide con uno de estudio, se
quita del estudio.

**Permiso.** El dueño autorizó el 24-dic subir los chats a su propio Colab, y solo ahí. A GitHub van el código y los números.

## 3. Cómo

| Decisión | Valor | Por qué |
|---|---|---|
| Modelo de partida | `intfloat/multilingual-e5-small` | Ya sabe español y cabe en una PC de 8 GB |
| Equipo | Google Colab gratuito, GPU T4 | La PC del negocio atiende clientes: entrenar ahí la tumbaría |
| Vueltas | 6 | Con 12 y 24 no mejora |
| Mensajes por paso, largo | 32; 64 pedazos de palabra | |
| Ritmo de aprendizaje | 0,00003 el modelo; 0,001 la capa nueva | |
| Repeticiones | 3, con distinto azar | Para no creerle a una casualidad |
| Faltas de ortografía | Se inventan en cada vuelta | La gente escribe apurada: «kiero saver» |
| Qué copia se guarda | La primera, no la mejor en el examen | Escoger mirando el examen sería hacer trampa |

Paso a paso:

1. `orbita-dataset` (Rust) saca los mensajes de la base, repartidos por conversación. `empacar_entender.py` arma `entender.zip`.
2. `entrenamiento/entender.ipynb` se abre en Colab con GPU T4 y se le sube el zip. Lo escribe `cuaderno.py`. Una pasada tarda cerca de dos minutos.
3. Devuelve `entender-listo.zip`: el modelo en 8 bits y sus notas.
4. `preparar.py` le quita los alfabetos que no se usan: de 250.002 piezas quedan 90.281, y de 113 MB, 54.
5. `crates/significado` lo lee en Rust con `rten`, sin Python. Unas 30 milésimas por mensaje, con la PC ocupada.

## 4. Qué salió

### ¿Sirven los chats reales?

Sí. La misma receta, tres veces con ellos y tres sin ellos; promedio de aciertos en la primera opción:

| | 201 reales | 199 difíciles | 51 raros |
|---|---:|---:|---:|
| Contestar siempre el mismo tema, sin leer | 25,4 % | 9,0 % | 7,8 % |
| Solo con frases escritas a mano | 56,0 % | 59,5 % | 52,3 % |
| **Con 386 mensajes reales además** | **67,5 %** | **61,6 %** | 49,0 % |

En lo raro no ayudaron: en los chats casi no hay de eso.

### ¿Estudiar más tiempo ayuda?

No. Medido en los mensajes de estudio, contestados por modelos que no los habían visto:

| Vueltas | Acierta | De lo que da por seguro (0,8), se equivoca en |
|---|---:|---:|
| **6** | **71,2 %** | **3 de 60** |
| 12 | 70,7 % | 26 de 216 |
| 24 | 71,0 % | 54 de 288 |

Con más vueltas acierta lo mismo y se cree seguro de lo que no sabe. **El límite son los ejemplos, no el tiempo.**

### ¿Solo o acompañado?

Acompañado. Solo, el modelo pierde contra las redes propias; juntos ganan, porque se equivocan en cosas distintas:

| Aciertos en la primera opción | Las dos redes | El modelo solo | **Los tres** |
|---|---:|---:|---:|
| 201 reales | 155 | 129 | **163** |
| 199 difíciles | 123 | 124 | **158** |
| 51 raros | 6 | **22** | 19 |

Regla de unión: si la red de siempre está segura (0,8), manda ella. Si no, se promedian los tres y el modelo pesa doble. Desde 0,55 se afirma; desde 0,4 se le pregunta al cliente.

### ¿Y en Órbita completa?

Mucho menos: 319 de 346 momentos reales, igual con el modelo que sin él. Las reglas ya resolvían lo común. Lo que más ha mejorado las conversaciones son las
correcciones de reglas que se encontraron conversando ([RESULTADOS.md](RESULTADOS.md), 1b). Hay que decirlo así: **el modelo suma en lo que nadie había previsto, no
reemplaza lo demás.**

### Ronda 4: más chats reales y tres maneras de estudiar

Colab gratuito, tarjeta T4. 517 mensajes reales con sus respuestas correctas, y el mismo examen de la mañana: 201 mensajes reales que no están en lo que estudia.

| Manera de estudiar | Tres semillas | Media |
|---|---|---|
| Suelto | 71,6 · 70,1 · 72,1 | 71,3 % |
| Con relleno | 71,1 · 71,1 · 71,6 | **71,3 %** |
| Ronda 2, de la mañana | — | 66,7 % |

La manera se eligió con los mensajes de estudio, sin mirar el examen: suelto 69,2 %, con relleno **71,0 %**, con lo que se dijo antes 68,9 %. Darle lo anterior no ayudó: el contexto lo resuelve mejor el
código (`razonar.rs`, `pistas.rs`), que sabe de qué vehículo se habla.

Reducido a 8 bits, como corre en la PC, acierta **143 de 201 (71,1 %)**; el de la mañana, 64,2 %. Seguro al 0,9 o más, acertó 56 de 56.

**Lo que no dice este número:** 71 % es el modelo solo, a la primera. En Órbita va detrás de las reglas y solo contesta donde ellas no dicen nada.

### La ronda 4 dentro de Órbita (26-dic): no se pone

Rust y Python dan el mismo tema en 868 de 878 mensajes, a 15 ms cada uno: la diferencia no viene de leerlo mal.

| Examen con chats reales | El que está (ronda 2) | Ronda 4 |
|---|---|---|
| 220 que enseñan | **202** | 201 |
| 126 que nunca vio | **115** | 112 |
| Casos buenos dañados / arreglados | — | 4 / 0 |

Los cuatro que daña son charlas donde tocaba callar o llamar a una persona, y contestó como si fuera un cliente. **Acertar más el modelo solo no quiere decir que Órbita conteste mejor.** Le faltan
ejemplos de lo que no es una compra.

## 5. Lo que no se logró o no se sabe

- **Préstamos, pagos atrasados y otras cosas que debe ver una persona:** solo hay ocho ejemplos reales. Los reconoce, sin seguridad.
- **Lee un mensaje suelto.** «Sí, ese» no significa nada sin lo anterior. La ronda 4 probó a darle también lo último que se dijo, y no mejoró: lo anterior lo junta el código.
- **Las notas tienen margen.** Con 201 mensajes, tres o cuatro puntos de diferencia pueden ser azar.
- **Dos de los ajustes se decidieron después de ver fallar tres casos del examen** (que mande la red segura y preguntar desde 0,4). Los números salieron de los mensajes de estudio, pero ese
  examen ya no es del todo ciego. Conviene renovarlo.
- **Es de un solo negocio** de vehículos usados en Quito. En otro rubro hay que volver a entrenar.

## 6. Qué mejorar, en orden

1. **Ronda 5, con más ejemplos de lo que no es una compra** (familia, bromas, cobros ajenos): ahí fue donde la ronda 4 dañó. Se mide igual, dentro de Órbita, antes de ponerla.
2. Más ejemplos de lo que debe ver una persona.
3. Un examen real nuevo, con conversaciones desde el 26-dic.
4. Que cada noche se propongan para anotar los mensajes en que los tres lectores no se ponen de acuerdo: son los que más enseñan.
5. Después de entender, escribir: el banco de frases del dueño y la prueba a ciegas ([PLAN.md](PLAN.md), 9.11 a 9.14).

## 7. Reglas que no se rompen

- Ningún chat, ni el modelo que aprendió de ellos, entra al repositorio. `preparar.py` se niega a escribir dentro de uno.
- El examen no se estudia ni sirve para escoger.
- Una versión se instala solo si pasa del 90 % en cada tipo de caso y no daña ninguno de los que ya salían bien.
- Si el modelo falta o falla, Órbita sigue leyendo con las redes de siempre.
