# Reservas y pagos

Un cliente dice que quiere reservar, abonar o pagar. Órbita lo entiende por lo que se habla, le pasa la cuenta, le pide el comprobante y lo
registra. **Que el dinero llegó lo dice siempre el dueño**: Órbita nunca lo da por hecho, ni aunque el comprobante se lea perfecto.

## Cómo va un trato

```
consulta → reserva pedida → por verificar → pagado → debe un saldo → faltan los papeles → papeles pagados → entregado
                                  ↘ rechazado: vuelve a donde estaba                         cancelado, desde cualquiera antes de entregar
```

Hay uno por cliente y vehículo, y uno solo abierto por vehículo: si dos escriben en el mismo segundo, la base deja pasar a uno y al otro se
le dice que ya está reservado.

| Pasa esto | Qué hace Órbita |
|---|---|
| Pregunta con cuánto se reserva | Se lo dice y le ofrece la cuenta. Todavía no aparta nada |
| Quiere reservar, abonar o pagar, o pide la cuenta | Le manda la cuenta tal cual está escrita, cuánto es, qué pasa con el abono si se arrepiente y que mande la foto del comprobante. El vehículo queda reservado para los demás |
| No se sabe cuál vehículo es | Se lo pregunta |
| Manda una foto y tiene un trato abierto | La lee en esta PC, la guarda con el trato, le dice que lo revisa y se lo cuenta al dueño: cuánto, de quién, por cuál, y si fue a otra cuenta |
| Manda una foto y no tiene ninguno | Le pregunta de qué es. Si es de un pago, abre el trato con lo que conteste |
| Manda su cédula | Se queda en el chat, para el contrato. No es un pago |
| Pregunta si ya llegó | «Todavía lo estoy revisando», hasta que el dueño lo diga |
| Pregunta cuánto le falta, o quiere llevárselo | El saldo exacto. Solo se lo lleva con todo pagado |
| Pregunta cuánto son los papeles | Si en su trato van incluidos, que ya están en el precio. Si no, lo que dice la configuración |
| Se arrepiente | Si no dio nada, el vehículo queda libre. Con dinero de por medio decide el dueño |

Mientras contesta una persona Órbita no le escribe al cliente, pero los comprobantes se registran igual.

## Lo que dice el dueño en su chat

No hay palabras fijas. Se entiende también por nota de voz.

| Se le dice | Qué hace |
|---|---|
| «Ana depositó los 200 de la moto» | Lo da por recibido. Si hay un comprobante esperando, es ese, y al cliente se le confirma. Con el primer pago el vehículo queda reservado también en AutoPublicador |
| «Ana me dio 400 en efectivo» | Lo registra aparte, sin comprobante |
| «Ana quedó en 1100 con papeles incluidos por la moto. Dio 300 en transferencia y 400 en efectivo» | Abre el trato que no existía, con su precio y cada pago por su lado. A la transferencia le busca su foto en el chat, aunque sea de hace días |
| «El comprobante de Ana no sirve» | Lo marca, el trato vuelve a donde estaba y al cliente se le pide otra vez |
| «Ana ya pagó los papeles» | Papeles listos. Si iban incluidos, lo dice y no los cobra otra vez |
| «Ana ya firmó el contrato de la reserva», «firmó el de la compra total» | Queda escrito cuál tiene. Con todo pagado, si falta el de la compra, se lo recuerda |
| «Dile a Ana que la moto aún la están arreglando», «ya está lista la moto de Ana» | No la invita a venir por ella hasta que esté. Al estar lista, se lo avisa |
| «A Ana le di los papeles» | Queda escrito, y cómo se los dio. No cambia el precio ni entrega el vehículo |
| «Ya le entregué la moto a Ana» | Entregado, solo si no debe nada. Con los papeles aparte, también tienen que estar pagados. Si no, dice qué falta. En AutoPublicador queda vendido |
| «Se cayó la venta de la moto», «cancela lo de Ana porque se arrepintió» | El vehículo vuelve a ofrecerse, también en AutoPublicador, y los comprobantes y el historial se conservan |
| Citar el aviso y contestar «sí» o «no» | Es de ese comprobante |

Lo mismo sin trato: con «se vendió el Sail» o «me reservaron el Corsa» deja de ofrecerse aquí y allá, y «del Sail di que se vendió» marca su
casillero. Un vehículo reservado ya no se puede vender a nadie más: no se ofrece, no se anuncia y a quien pregunta se le muestran otros.

Aquí «cancelar» es pagar: «Ana ya canceló la reserva» suma un pago, no anula nada. Para anular, «cancela lo de Ana» o «se cayó el trato de Ana».

Le contesta ahí mismo cómo quedó: precio, cuánto lleva y cuánto falta. Si hay dos con ese nombre, o no se sabe de quién habla, pregunta: no
elige por él. Si pasan tres horas con un comprobante sin revisar, o un día sin que el cliente deposite, se lo recuerda una vez.

En su propio chat también puede probar como si fuera un cliente: ese trato es de prueba y no aparta ningún vehículo de verdad.

## Lo que hay que configurar

En **Respuestas automáticas → Cómo habla**. Vacías de fábrica: si falta una, Órbita no la inventa y se lo pregunta al dueño. Sin la cuenta no
se abre ningún trato.

| Frase | Qué es |
|---|---|
| `cuenta_para_pagos` | La cuenta, como se le manda al cliente |
| `reserva_porcentaje`, `reserva_minimo`, `reserva_tope` | Con cuánto se reserva |
| `reserva_politica` | Qué pasa con el abono si se arrepiente. Se dice antes de que deposite |
| `papeles_valor` | El traspaso, cuando no va incluido |

## Dónde se ve

- **Citas y avance → Citas**: los tratos abiertos arriba, primero los que esperan al dueño, con lo que tiene que escribir y su historial.
- **Vehículos**: quién lo está pagando, en qué va y cuánto falta. Solo lo ve el dueño.
- En la copia de seguridad diaria van los tratos, los pagos y todo lo que les pasó. Las fotos de los comprobantes se copian aparte, en
  `copias/comprobantes`, y no se borran con las copias viejas.

## Dónde está

`crates/intenciones/src/tratos.rs` entiende al cliente y al dueño; `comprobante.rs` lee la foto; `crates/datos/src/tratos.rs` guarda y es el
único que mueve un estado; `crates/servidor/src/tratos.rs` decide qué se dice. Las pruebas, en `crates/servidor/tests/automatico.rs`: de la
reserva a la entrega, el pago mixto, la foto sin trato, el rechazo, los papeles, la venta que se cae y dos teléfonos a la vez.
