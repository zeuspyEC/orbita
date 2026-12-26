<h1><img src="docs/marca/portada.webp" alt="Órbita: tus canales y tus clientes, alrededor de un solo lugar"></h1>

Una sola bandeja para WhatsApp y, más adelante, Facebook, Messenger, Instagram y TikTok. Núcleo propio en Rust, en tu propia PC.

![Órbita: los canales en el centro y los clientes que esperan alrededor](docs/capturas/orbita.webp)

No es un adorno: es la bandeja. Quien acaba de escribirte está junto al sol; si nadie le responde, se va alejando. Cada cliente
lleva la insignia de su canal y un arco que se cierra con el tiempo que espera. Cuando entra un mensaje, sale una onda del color
de su canal.

> **Estado: en desarrollo, y en uso.** Recibe y contesta WhatsApp en un negocio real desde diciembre de 2026. Lo automático viene
> apagado: lo enciende el dueño.
> Facebook, Messenger, Instagram y TikTok están en el [plan](docs/PLAN.md), no conectados.

## Qué hace hoy

- **WhatsApp en tiempo real.** Cada mensaje se confirma a WhatsApp solo cuando ya está en la base. Si se corta la luz,
  WhatsApp lo vuelve a entregar y no se duplica.
- **Historial.** Guarda lo que el teléfono entrega al vincular, y puede importar un chat exportado.
- **Ediciones, eliminaciones y confirmaciones** de lectura, aplicadas solo si vienen de quien corresponde.
- **Entiende qué pide el cliente** (precio, fotos, crédito, su presupuesto…), aunque escriba con faltas. Reglas propias y una
  [red neuronal propia](docs/RED.md) de 1,7 MB, en la misma PC: ningún texto sale a ningún servicio.
  Si el dueño quiere, se le suma un modelo de significado [entrenado con sus chats](docs/ENTRENAMIENTO.md) en su propio Colab.
- **[Aprende y se mide sola](docs/CEREBRO.md):** pregunta al dueño lo que no sabe, lo recuerda, repasa dónde falló y estudia de madrugada.
- **Lee capturas de Messenger:** saca el nombre, el teléfono, el carro y lo que pidió, y arma la conversación.
- **[Aplicación para el teléfono](docs/MOVIL.md)** que vibra según lo urgente.
- **Copias de seguridad** diarias, con huella de cada archivo y restauración incluida.
- **Fotos, audios y documentos:** lo reciente baja solo; lo antiguo, cuando lo pides.
- **Respuestas propuestas** con tus propias frases, que una persona revisa antes de enviar.
- **Respuestas automáticas** con tus reglas y los datos de tus vehículos. Nacen apagadas; se encienden para todos o en un
  solo chat, y se pueden dejar observando sin enviar. Si no saben qué decir, callan y te llaman.
- **Seguimiento:** quien deja de contestar recibe unos pocos mensajes, en días distintos. Cuando quiere venir o
  negociar, la conversación pasa a una persona.
- **Escribir a varios,** de uno en uno, con minutos de por medio, un máximo al día y botón de parar.
- **[Reservas y pagos](docs/TRATOS.md):** pasa tu cuenta, lee el comprobante, lleva la cuenta de cuánto falta y no confirma nada hasta que
  tú digas que llegó.
- **Catálogo de vehículos,** propio o traído de otro sistema, con un PDF siempre al día. Lo que se reserva o se vende queda igual en los dos lados.
- **Escucha las notas de voz** en tu propia PC y escribe lo que dicen. Si se entiende bien, contesta a eso; si no, te llama.
- **Recomienda según lo que busca:** presupuesto, caja, combustible, tipo o año. Solo afirma lo que dice el catálogo.
- **No molesta:** a quien no contesta no se le insiste, y quien pide que no le escriban no recibe nada más. A quien ya compró en el negocio se le
  puede ofrecer otro más adelante.
- **Bandeja** con búsqueda, estados, atajos de teclado, tres ambientes y versión para teléfono.
- **Dice la verdad sobre sí misma:** si el conector se cae, aunque sea de golpe, la pantalla lo avisa.

![Una conversación](docs/capturas/conversacion.webp)

Tres ambientes: oscuro, en negro puro para pantallas AMOLED; neutro, en grafito, para estar horas delante; y claro, donde la
galaxia es tinta de color en agua. Dentro de una conversación, todo lo que brilla lleva el color de su red.

| Neutro | Claro | Teléfono |
|---|---|---|
| <img src="docs/capturas/neutro.webp" width="380" alt="La galaxia en el ambiente neutro"> | <img src="docs/capturas/claro.webp" width="380" alt="La galaxia en el ambiente claro"> | <img src="docs/capturas/telefono.webp" width="105" alt="La galaxia en un teléfono"> |

La galaxia es código propio en WebGL, sin librerías ni imágenes: gas en turbulencia, un sol con superficie y cinco brazos, uno
por red. El dibujo y los botones comparten una sola cámara en perspectiva. Va a 60 cuadros por segundo en una gráfica integrada
Intel HD 620, se detiene cuando no se ve y respeta «reducir movimiento».

## Cómo está hecho

![El camino de un mensaje](docs/marca/camino.svg)

| Pieza | Qué es |
|---|---|
| `crates/orbita` | El programa que se abre: enciende lo demás, lo repone si se cae y lo cierra en orden |
| `crates/conector` | Mantiene la sesión de WhatsApp, guarda lo que llega y envía lo que se puso en la cola |
| `crates/servidor` | HTTP y tiempo real, con la interfaz incrustada en el ejecutable |
| `crates/datos` | PostgreSQL: migraciones, bandeja, mensajes sin duplicar, auditoría y cola de tareas |
| `crates/whatsapp` | Traduce WhatsApp al modelo común |
| `crates/intenciones` | Qué pide un cliente, por reglas. Solo lee texto |
| `crates/red` | La red neuronal que entiende lo mal escrito |
| `crates/significado` | Lee por lo que significa, con un modelo ajustado a los chats del negocio. El modelo es privado y opcional ([cómo se entrenó](docs/ENTRENAMIENTO.md)) |
| `crates/dataset` | Arma, con las charlas del negocio, lo que se estudia y lo que se examina. El resultado es privado |
| `crates/vista` | Lee capturas de pantalla con el lector de Windows |
| `crates/voz` | Notas de voz a texto. Un programa aparte, que solo ocupa memoria mientras escucha |
| `crates/historial`, `crates/importador` | Chats exportados desde el teléfono |
| `crates/sonda-whatsapp` | Vincula un teléfono y comprueba qué entrega |
| `movil` | La aplicación de Android: Java sin librerías |
| `interfaz` | Svelte 5 y TypeScript, sin dependencias en la página final |

El conector es un proceso aparte: reiniciar la interfaz no corta WhatsApp. Más en
[arquitectura](docs/ARQUITECTURA.md), [decisiones](docs/DECISIONES.md) e [historial](docs/HISTORIAL.md). Qué trae cada
[versión](docs/VERSIONES.md) y qué se ha [medido](docs/RESULTADOS.md).

## Ponerlo en marcha

Necesitas [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 o posterior y PostgreSQL 16 o posterior.

```bash
cd interfaz && npm ci && npm run build && cd ..     # la interfaz va dentro del servidor: primero
cargo build --release --workspace                   # en Windows sin Visual Studio: bash compilar.sh build --release --workspace

```

**En Windows** abre `target/release/orbita.exe`. Crea su base, enciende el servidor y WhatsApp, y se queda junto al reloj: desde
ahí se abre, se cierra y se elige si arranca con la PC. La primera vez pide crear tu cuenta; después, pulsa «Conectar» y escanea
el QR. Busca PostgreSQL en `Archivos de programa` o en una carpeta `pg` a su lado. Todo queda en `%LOCALAPPDATA%\Orbita`.

**En otro sistema**, `ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> target/release/orbita terminal` hace lo mismo sin icono, y
muestra la dirección. Solo se ha probado en Windows.

Para verla sin teléfono, con datos inventados: ejecuta `target/release/examples/demostracion` (compila con `--examples`)
sobre una base vacía y entra con `duena@ejemplo` y `clave de ejemplo`.

## Pruebas

```bash
ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> bash pruebas.sh             # datos, servidor y WhatsApp
ORBITA_PG_BIN=<carpeta con initdb y pg_ctl> bash pruebas-interfaz.sh    # la interfaz en Chrome
```

Usan un PostgreSQL temporal y solo datos inventados. Las de la interfaz abren Chrome contra el servidor real: cortan el
servidor, retrasan la red, hacen competir a dos personas y revisan accesibilidad en cuatro tamaños y tres ambientes.

## Lo que conviene saber

- Lo automático sale de uno en uno, con límites y separación entre envíos. **No evita que WhatsApp limite un número:** escribe
  solo a quien te escribió o aceptó recibirlo.
- Para WhatsApp usa [whatsapp-rust](https://crates.io/crates/whatsapp-rust), que se vincula como un dispositivo más. **No
  es una vía oficial de Meta:** WhatsApp puede limitar o bloquear un número. Úsala con uno que puedas arriesgar.
- Las conversaciones son de tus clientes. Órbita las guarda en tu PC y no las envía a ningún sitio; cuidarlas es
  responsabilidad tuya.

## Licencia

[MIT](LICENSE); lo de terceros, en [TERCEROS.md](TERCEROS.md). WhatsApp, Facebook, Messenger,
Instagram y TikTok son marcas de sus dueños; este proyecto no está afiliado a ellos.
