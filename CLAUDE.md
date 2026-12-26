# CLAUDE.md

Responder en español claro. Estado y pendientes: [docs/PLAN.md](docs/PLAN.md). Porqués: [docs/DECISIONES.md](docs/DECISIONES.md).

Antes de cambiar cómo responde Órbita, leer [docs/VISION.md](docs/VISION.md): el objetivo del dueño.
Todo cambio en lo que entiende (reglas, redes, modelo, orden) cumple [docs/GUIA-ENTRENAMIENTO.md](docs/GUIA-ENTRENAMIENTO.md), el contrato del dueño, y deja su bitácora ahí.

## Reglas

- Quien ayuda en el código no envía mensajes reales ni inicia campañas sin autorización expresa del dueño. Órbita nace apagada y contesta sola
  únicamente donde él la encendió; en el negocio que la usa, desde el 22-dic-2026.
- No cansar a nadie: ni insistir a quien no contestó cuando se le volvió a escribir, ni escribir a quien está en «No molestar».
- Ningún dato real entra al repositorio: ni mensajes, ni teléfonos, ni sesiones, ni claves. Las pruebas usan datos inventados.
- Nunca dos programas con la misma sesión de WhatsApp. Cerrar el conector de forma limpia, no matarlo.
- No mostrar como conectado o terminado algo que no lo está.
- Antes de cerrar una pieza, provocar sus fallos: corte, repetición, llegada tardía, dos a la vez, servidor mudo.

## En cada mejora

- Lo que falle se corrige en ese momento, con una prueba que lo habría detectado. No se deja anotado «para después».
- Distinguir siempre lo implementado, lo probado y lo que falta demostrar. Un resultado bueno no cierra la revisión.
- Cada botón hace algo real. Nada decorativo, simulado ni con datos inventados dentro del producto.
- El diseño acompaña: legible, fluido, sin gastar recursos de más y usable en pantallas pequeñas.
- Los datos no se pierden en silencio: lo que no se pudo leer o guardar queda anotado y se dice.
- Antes de tocar datos reales: copia comprobada, y comparación fila por fila después.
- Actualizar `docs/` en el mismo cambio: estado en PLAN, porqués en DECISIONES, causas en HISTORIAL, medidas en RESULTADOS, y lo que nota quien la usa
  en VERSIONES. Se añade y se corrige con fecha; lo anterior no se borra.
- Un caso real nuevo entra con su prueba y con variaciones de la frase. Si un cambio daña uno solo de los que ya estaban bien, no se instala.

## Recursos al compilar y probar

Probado en un portátil de 4 hilos y 8 GB que además tiene Órbita en uso. Valores de ese equipo; en otro, medirlos de nuevo.

- Una sola cosa pesada a la vez: compilar (la librería de WhatsApp llega a 2 GB), las pruebas en Chrome, o el modelo de voz.
- `compilar.sh` usa un hilo y prioridad baja; súbelo con `ORBITA_HILOS` solo si la máquina está libre.
- `orbita-voz` comprueba que el sistema pueda darle 1,5 GB antes de abrir el modelo (usa unos 1,2 GB), va con prioridad baja y se cierra a los
  90 s sin trabajo. Si no hay memoria, el servidor espera y lo intenta después.
- La interfaz se compila antes que Rust y nunca mientras Rust compila: va incrustada en el servidor.
- Si una prueba falla con la PC ocupada (error 10022 de Windows, `PoolTimedOut`), repetirla sola antes de tocar código.
- Las pruebas deben pasar en una máquina limpia: GitHub Actions lo comprueba en cada cambio.
- Primero conservar, después limpiar. Lo que no va al repositorio (modelos, mediciones, evidencias, datos privados) se guarda
  fuera de él y fuera de las carpetas temporales, con un inventario. No se borra nada hasta cerrar la etapa.

## Comandos

```bash
(cd interfaz && npm ci && npm run build)            # antes que el servidor: va incrustada
bash compilar.sh build --workspace                  # siempre --workspace
bash compilar.sh clippy --workspace --all-targets
ORBITA_PG_BIN=<...> bash pruebas.sh --no-fail-fast
ORBITA_PG_BIN=<...> bash pruebas-interfaz.sh        # capturas en target/capturas
ORBITA_PG_BIN=<...> bash local.sh base              # base de esta PC; datos en %LOCALAPPDATA%\Orbita
```

Las dependencias de desarrollo no deben pedir opciones que el programa no use: recompilarían la librería de WhatsApp.
