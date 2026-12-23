# Seguimiento: a quién volver a escribirle, cuándo, con qué y cuándo parar

Todo lo que Órbita escribe **sin que el cliente acabe de escribir** se decide en un solo lugar: `crates/servidor/src/seguimiento.rs`.
Este documento es su plan. Si algo del seguimiento cambia, cambia aquí y allí.

## Por qué importa tanto

Punto de partida, medido el 21-dic-2026 sobre 90 días (123 clientes con los que se habló):

| De 76 que siguieron escribiendo | | |
|---|---|---|
| Quedaron en venir | 14 | 18 % |
| Con interés, falta la fecha | 11 | 14 % |
| Curiosos, o dejaron de escribir | 51 | 67 % |

La meta es 83 %. Contestar mejor ayuda, pero la mayor parte de los que faltan **ya se calló**: solo el seguimiento los alcanza.

Lo que se vio en 181 intentos de escribir sin que el cliente acabara de escribir (son datos observados, no un experimento:
a quién se le mandó cada cosa no fue al azar):

| Qué se mandó | Contestaron |
|---|---|
| Un texto a quien se había callado | 10 de 16 |
| El catálogo en PDF, sin una palabra | 1 de 83 |
| Antes de un día de silencio | 6 de 12 |
| De uno a tres días | 3 de 14 |
| De tres a siete días (casi todo, PDF solo) | 0 de 44 |

## Reglas

- **S1. A una persona por vez.** Es la regla principal del negocio. Seguimientos, recordatorios y aperturas comparten **un solo
  turno por número**: sale uno, pasan de 4 a 9 minutos, sale otro. Nunca es un envío masivo.
- **S2. Un cliente tiene como mucho un toque por delante.** Se calcula de nuevo cada vez que algo cambia: no hay listas viejas.
- **S3. Cada toque trae algo.** Un día para venir, un vehículo que llegó, uno parecido, una pregunta que ayuda. Nunca dos veces la
  misma frase y nunca un PDF solo.
- **S4. Según las ganas que se le notan** (`interes.rs`):

  | | Primer toque | Después | En total |
  |---|---|---|---|
  | **Listo** (65 o más) | 3 horas | al día siguiente y a los 2 días | 3 |
  | **Interesado** | lo que diga la regla (24 h) | 48 y 72 h | 3 |
  | **Mirando** (menos de 25) | el doble de lo que diga la regla | nada más, salvo que llegue algo para él | 1 |
  | La llevaba una persona, o quedó en avisar | 48 h | 6 días | 2 |
  | Le abrimos nosotros y no contestó | 48 h | nada más | 1 |

- **S5. A su hora.** Si el cliente suele escribir a cierta hora, se le escribe cerca de esa hora, siempre dentro del horario para
  escribir primero (de fábrica, 8:30 a 20:00).
- **S6. Corto:** uno o dos mensajes y una sola pregunta.
- **S7. Se detiene** si dice que no, se despide, está en ignorados, ya se cerró, tiene cita, lo atiende una persona, no le llega el
  mensaje (un solo visto), se acabaron los toques o WhatsApp limitó el número.
- **S8. La cita también se sigue:** recordatorio unas horas antes; si no vino, se le ofrece otro día; si vino y no se decidió, al día
  siguiente se le pregunta qué le pareció.
- **S13. Si algo cambia, se le avisa antes de que pierda el viaje.** Si el dueño cierra un día, a quien tenía visita se le dice enseguida, con el
  motivo, y se le proponen otros. Si se vende el carro por el que venía, o del que esperaba un dato, se le dice y van los parecidos; si venía
  ese mismo día se espera veinte minutos, porque puede ser quien se lo está llevando. Y a quien se calló mirando uno que acaba de venderse se le
  cuenta eso, en vez de preguntarle si le sigue interesando.
- **S9. Avisar cuando llega lo que buscaba** es la mejor razón para escribir. Solo una vez por vehículo y por cliente.
- **S10. Se aprende.** De cada toque queda la frase usada y si contestó. Sale más la que más contestan (`aprender.rs`).
- **S12. Ponerse al día.** A quien ya esperaba cuando se encendió Órbita no se le contesta solo. El dueño ve lo que se le diría, elige, y
  salen con el mismo turno de S1. Si el cliente vuelve a escribir, o hablaba de un día que ya pasó, no sale: lo ve una persona.
- **S11. El dueño manda.** Ve la fila completa con el motivo de cada uno, y puede adelantar, dejar para mañana o quitar.

## Orden cuando varios tocan a la vez

0. Ese día no se atiende, o el carro por el que venía ya no está. 1. Recordar una cita de hoy. 2. Quien no vino o acaba de venir. 3. Listo para comprar. 4. Llegó lo que buscaba. 5. Interesado.
6. Lo que llevaba una persona. 7. Aperturas. 8. Mirando.

## Cómo se sabe si funciona

- De cada clase de toque: cuántos salieron y cuántos contestaron en 24 horas.
- El embudo de citas, por semana.
- Mensajes sin respuesta en 30 días (793 al empezar): tiene que **bajar** aunque se siga a más gente.

## Estado

| | |
|---|---|
| Un solo turno por número para todo | Hecho |
| Agenda de toques calculada, con motivo y hora | Hecho |
| Cadencia según las ganas y la hora del cliente | Hecho |
| Seguimiento de la cita: recordar, no vino, qué le pareció | Hecho |
| Avisar cuando llega lo que buscaba | Hecho |
| Pantalla «Lo que sigue» | Hecho |
| Ponerse al día, de uno en uno (`al_dia.rs`) | Hecho y probado con datos inventados; falta usarlo con clientes |
| Medir cada clase de toque | Hecho; faltan toques reales |
