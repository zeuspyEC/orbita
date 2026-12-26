# Auditoría de cumplimiento

Hecha el 25-dic-2026 sobre el código de la 0.2.0. Se actualiza en cada ronda. Los datos privados (chats, modelos, tandas) no están en el repositorio.

**Cómo leer el estado.** «Cumple» quiere decir que se comprobó con una prueba en el código nuevo. **Ninguna fila quiere decir que ya funciona con clientes:** en el negocio sigue la 0.1.0,
y la 0.2.0 no está instalada.

Mediciones usadas:

| Medición | Resultado | Cuándo |
|---|---|---|
| Batería automática completa (t33) | 514 pasan, 24 fallan | 25-dic, 21:56 |
| Batería después de corregir (t34) | 526 pasan, 12 fallan | 25-dic, 22:26 |
| Segunda vuelta de correcciones (t35) | 536 pasan, 3 fallan | 25-dic, 22:47 |
| Con lo de después de una llamada (b36) | 537 pasan, 4 fallan | 25-dic, 23:05 |
| Con la búsqueda por características (b40) | 541 pasan, 1 falla | 25-dic, 23:49 |
| **Con «Ponerme al día» (b43)** | **546 pasan, 0 fallan, 1 apartada** | 26-dic, 0:48 |
| **Corregidas las tandas S, T, U y V (b62)** | **550 pasan, 0 fallan**; clippy sin avisos | 26-dic, 6:54 |
| Examen con chats reales | 202 de 220 y 115 de 126, ninguno dañado | 26-dic, 6:37 |
| Corregidas la W y la X (b66) | 550 pasan, 0 fallan; clippy sin avisos; examen 202 y 115 | 26-dic, 8:04 |
| Tandas selladas S a Y, leídas a mano | 10, 12, 12, 12, 12, 11 y 10 de 20; con fallas graves todas menos la Y | 26-dic, de 2:39 a 8:05 |
| Conversaciones enteras nuevas, a la primera | lo simple 86 a 90 %; lo enredado 20 a 50 % | 25-dic, antes de los últimos cambios |

## Matriz

| # | Requisito | Estado | Evidencia y prueba | Qué falta |
|---|---|---|---|---|
| 1 | Los 28 casos | Parcial | `maestro.rs`; pruebas `lo_que_corrigio_el_dueno_de_lo_suyo` y `lo_que_corrigio_el_dueno_al_vender`. Pasan en b62 | Probarlos conversando con la versión final |
| 2 | Lo corregido en las tandas | Parcial | `casos_reales.rs`; las tandas se corrieron antes de los últimos cambios | Repetirlas: no se sabe si algo se dañó |
| 3 | Frases enteras, partidas y ambiguas | Parcial | `razonar.rs`, `pistas.rs`; tandas N a R: de 4 a 10 bien de 20 a la primera | Es la falla más grande |
| 4 | De qué vehículo se habla | Parcial | `hilo.rs`, `catalogo.rs`; `sabe_de_cual_se_habla_sea_cual_sea_el_carro` | Pasa en b62. Falta medirlo en charlas largas |
| 5 | Contexto y seguir después de una persona | Parcial | `retoma_con_calma_lo_que_llevaba_una_persona`, `ayuda_en_el_chat_que_una_persona_dejo_solo` | Medirlo en charlas largas nuevas |
| 6 | Saludos y charlas simples | Parcial | Tandas K 86 %, L 90 %, M 70 % a la primera | M está debajo del 90 % |
| 7 | Catálogo al momento, solo lo relacionado | Parcial | `que_ofrece`, `el_catalogo_completo_se_manda_una_sola_vez` | Probarlo contra el catálogo real con la 0.2.0 instalada |
| 8 | Disponible, reservado, vendido | Parcial | `antes_de_mandar`; `si_se_vende_justo_antes_de_enviarlo_no_se_ofrece` | Pasa en b62; falta verlo con la 0.2.0 instalada |
| 9 | Descuentos y mínimos | Parcial | `negociar.rs`, migración 0043; `negocia_por_pasos_hasta_el_minimo` | Pasa en b62 |
| 10 | Lo que se cobra por vender el del cliente | Parcial | El valor está en las frases del dueño, no en el código, como él pidió. `seguido.rs`; `cuanto_se_cobra_por_venderlo`. Aclarado el 25-dic, 22:15: se descuenta cuando se vende, nada al inicio | Que la respuesta corta diga cuándo se descuenta, y probar que no se mezcle con la diferencia que ofrece un cliente ni con los papeles |
| 11 | Recibir carros y motos | Parcial | `lo_suyo.rs`; `vende_el_suyo_de_principio_a_fin` | Pasa en b62 |
| 12 | Visitas, recordatorios, quien no vino | Parcial | `la_cita_se_anota_se_confirma_y_se_recuerda`, `tras_una_visita_sigue_segun_lo_que_cuente` | Los recordatorios están en pausa hasta instalar |
| 13 | 24/7, pausa por chat, de uno en uno | Parcial | `horario.rs`; `de_noche_tambien_se_contesta_y_se_puede_apagar`, `aunque_escriban_varios_a_la_vez_se_le_habla_a_uno_por_vez` | Pasa en b62 |
| 14 | Capturas de Messenger | Parcial | `vista/src/captura.rs`, `capturas.rs`; 5 pruebas con texto inventado | No hay nota con capturas reales, y una vez tomó el título del anuncio como nombre |
| 15 | Audios en español | Parcial | `crates/voz`; 19 de 210 notas salían con palabras en inglés | Contar cuántas quedan después del arreglo |
| 16 | No repetir, no callar | Parcial | `sabido.rs`; `a_ninguno_lo_deja_sin_respuesta` | La W encontró tres silencios, corregidos con una regla general (H-305); en la X y la Y no hubo ninguno |
| 17 | Aprender de chats nuevos | Parcial | `aprender.rs`, `cerebro.rs`; tres rondas en Colab, de 66,7 a 71,3 % | La ronda 4 se midió dentro de Órbita el 26-dic y no se puso: dañaba cuatro casos. Entrenar lo lanza una persona |
| 18 | Señales junto al nombre | Parcial | `Principal.svelte` | Volver a correr el recorrido de pantallas |
| 19 | Todo sincronizado | No verificado | Pruebas por partes con catálogo y WhatsApp de mentira | Solo se comprueba instalando |
| 20 | Documentos e informes | Parcial | `docs/`; informe de AWA del 24-dic en Word y PDF | El de AWA quedó viejo. Software Seguro tiene evidencias, no documento. Falta el general |
| 21 | Seguridad, privacidad, reversión | Parcial | `servidor/tests`, revisor antes de cada subida, ataques de laboratorio | Ensayar la vuelta a la 0.1.0 con una copia de la base |
| 22 | Versiones, GitHub, despliegue | Parcial | Lo del 25 y 26-dic, subido | En el negocio sigue la 0.1.0 |

## Los diez problemas que más pesan

1. Con conversaciones enredadas nuevas acierta entre 2 y 5 de cada 10.
2. Los clientes todavía hablan con la 0.1.0: nada de lo nuevo les llega.
3. Lo del 25-dic no estaba subido y GitHub quedó en rojo.
4. El examen real y las tandas no se han repetido con el código de la noche.
5. El cobro por vender, la diferencia que ofrece un cliente y los papeles no tienen una prueba que los distinga.
6. Las respuestas de los 28 casos fallaban en parte.
7. No hay medida de las capturas reales de Messenger.
8. El oído se corrigió, pero no se ha vuelto a contar.
9. El mejor modelo entrenado no está en uso ni medido dentro de Órbita.
10. La vuelta atrás a la 0.1.0 no se ha ensayado con la base ya cambiada.

## Artefactos

| Encontrado | Ausente o viejo |
|---|---|
| Los 28 casos en PDF y texto | Nota de las capturas de Messenger |
| Modelos de las rondas 1, 2 y 4, con sus resultados | Ronda 3: no se corrió, la 4 la reemplaza |
| Tandas A a S y sus guiones; examen real de 346 momentos | Resultados de la tanda S |
| Evidencias de ataques y dependencias (Software Seguro) | Documento de Software Seguro |
| Informe de AWA en Word y PDF, del 24-dic | Informe general y la puesta al día del de AWA |

## Orden de trabajo

1. Batería en verde, revisión del código y pantallas.
2. Subir a GitHub y verlo en verde.
3. Examen real y tandas ya corregidas, para ver si algo se dañó; después la tanda S, escrita sin ver las respuestas.
4. Ronda 5 del modelo, oído y capturas, con medida antes y después.
5. Ensayo de instalar y volver atrás sobre una copia.
6. Informes.
7. Instalar, con el dueño presente.
