# La aplicación del teléfono

Android 8 o posterior. Java sin librerías: 34 KB. No tiene datos propios: muestra la Órbita de la PC y avisa.

## Qué hace

- **Avisa según lo urgente.** Un cliente negociando o por llegar vibra fuerte y vuelve a vibrar una vez si en cuatro minutos nadie lo vio; una
  visita acordada vibra corto; lo demás llega sin ruido. De 23:00 a 7:00 todo llega sin ruido.
- **Se quita solo** el aviso de quien ya fue atendido, desde WhatsApp o desde la PC.
- **Tocar un aviso abre ese chat.** Desde el aviso también se puede llamar.
- **Recibe capturas:** en Messenger, *Compartir → Órbita*. Las lee la PC, arma los mensajes y los enseña antes de enviar nada.
- Avisa si en quince minutos no logra llegar a la PC.

## Cómo llega a la PC

Por la red privada de [Tailscale](https://tailscale.com), que va cifrada y no abre nada a internet. En la PC, una sola vez:
`tailscale serve --bg --http=80 127.0.0.1:18100`. El teléfono tiene que tener Tailscale conectado; si no, no hay avisos.

La aplicación pregunta y la PC contesta apenas pasa algo, o a los cuatro minutos: llega al instante sin preguntar a cada rato. Usa la misma sesión
que se abre en la pantalla. La contraseña no se guarda, y la sesión no se copia a la nube ni a otro teléfono.

## Construirla

```bash
ORBITA_ANDROID=<carpeta con jdk-* y sdk/> ORBITA_MOVIL=<carpeta privada> ORBITA_ENTREGA=<datos de Órbita>/movil bash movil/construir.sh
```

La carpeta privada lleva `config.json`, `{"url": "http://la-pc.su-red.ts.net"}`, y ahí queda la firma. **Hay que guardarla:** sin ella Android no
deja actualizar, solo reinstalar. Para que los teléfonos se actualicen se sube `versionCode` en `AndroidManifest.xml`.

## Instalarla

En el navegador del teléfono se entra a Órbita y aparece **Instala Órbita en este teléfono**. Android pide permiso para instalar desde el navegador,
porque no viene de la tienda. Al entrar pide tres cosas, y las tres hacen falta para que avise con la pantalla apagada: los avisos, no limitar la
batería y, en Xiaomi, *Inicio automático*. Las versiones nuevas las ofrece la propia aplicación.

## Lo que falta comprobar

Construida, firmada y revisada con el analizador de Android (0 errores). La página que muestra, el salto al chat y las capturas se probaron en un
navegador con tamaño de teléfono. **Todavía no en un teléfono real:** falta ver que cada marca respete la vibración y no cierre el servicio.
