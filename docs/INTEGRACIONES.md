# Facebook, Messenger, Instagram y TikTok

Qué hace falta para conectarlos de forma oficial. Revisado el 20 de diciembre de 2026 en la documentación de cada
empresa. **Hoy Órbita solo conecta WhatsApp**: nada de lo que sigue está construido ni probado.

| Canal | Cuenta | Quién escribe primero | Plazo para responder | Permiso |
|---|---|---|---|---|
| Messenger | Página de Facebook | El cliente | 24 horas; 7 días si contesta una persona, con permiso aparte | Aplicación de Meta con `pages_messaging` |
| Instagram | Profesional | El cliente | 24 horas | Aplicación de Meta con `instagram_business_manage_messages` |
| TikTok | Empresa verificada o con acceso avanzado | Sin confirmar | Sin confirmar | Solicitud aprobada por TikTok |

## Lo que cambia respecto a WhatsApp

- **No hay QR.** Se crea una aplicación de desarrollador y la empresa la autoriza.
- **Avisan a una dirección pública con HTTPS.** Órbita vive en tu PC y solo escucha en ella. Haría falta un
  intermediario propio que reciba cada aviso, compruebe su firma y se lo entregue a Órbita.
- **Retomar a los días casi nunca se puede.** Pasado el plazo no se puede escribir: el seguimiento y «Escribir a
  varios» tendrían que quedarse callados en estos canales.

## Meta

- Instagram: con cuentas propias, o agregadas a la aplicación, basta el acceso estándar; para cuentas ajenas hace falta
  el avanzado. **Duda abierta:** la página de avisos automáticos pide el avanzado y verificar la empresa, y la de
  mensajes no. Se sabrá al crear la aplicación.
- Responder después de 24 horas exige que Meta apruebe «Human Agent», y es para que conteste una persona.
- Los chats de Marketplace hechos desde un perfil personal no son mensajes de una página. No he encontrado una vía
  oficial para leerlos.

Fuentes: [envío por Messenger](https://developers.facebook.com/docs/messenger-platform/reference/send-api/),
[mensajes de Instagram](https://developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login/messaging-api/),
[avisos de Instagram](https://developers.facebook.com/documentation/instagram-platform/webhooks/setup).

## TikTok

- Su API de mensajes está en beta abierta e incluye Latinoamérica. No funciona con cuentas del Espacio Económico
  Europeo, Suiza ni Reino Unido.
- Solo sirve para cuentas de empresa verificadas o con acceso avanzado; una cuenta común tiene que subir de nivel.

Fuentes: [quién puede usarla](https://business-api.tiktok.com/portal/docs/access-to-business-messaging-api/v1.3),
[estado y regiones](https://business-api.tiktok.com/portal/docs/business-messaging/v1.3).

## Para empezar

1. Crear la aplicación en developers.facebook.com con la página y la cuenta profesional del negocio.
2. Agregar como probadora a una persona del equipo y confirmar qué deja hacer el acceso estándar.
3. Con eso resuelto, construir el intermediario y el canal. Antes sería programar contra suposiciones.
