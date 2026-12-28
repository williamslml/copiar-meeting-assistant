# Guía de uso

Para quien usa copIAr en una reunión, una presentación o una sesión de estudio. Cómo descargarlo, abrirlo por primera vez y actualizarlo está en [Instalación](../README.md#instalación).

## Antes de empezar

- Un equipo con Windows 10 u 11 de 64 bits.
- Audífonos o altavoces: la aplicación escucha el audio del sistema. Si vas a practicar o a activar el micrófono, mejor audífonos.
- Una clave de [Google AI Studio](https://aistudio.google.com/apikey).
- Permiso para usar un asistente, según las normas de tu reunión y la ley sobre escuchar conversaciones.

## Tareas

### Conectar tu clave

1. Abre **Conexión**.
2. Pega tu clave en **Clave API de Gemini**, con Ctrl+V o con el botón derecho → **Pegar**. Sustituye a la que hubiera.
3. Pulsa **Probar conexión** y espera a que termine.
4. Pulsa **Continuar**.

Al terminar, ves el estado **Conectado**.

### Usar varias cuentas

Si tienes varias cuentas de Google, cada una tiene su propia cuota gratuita y la app puede pasar de una a otra.

1. Entra en [Google AI Studio](https://aistudio.google.com/apikey) con la otra cuenta y crea una clave.
2. En **Conexión**, en *Claves de API*, pulsa **Agregar clave**.
3. Ponle un nombre, pega la clave y pulsa **Probar**.

Se usan por orden, empezando por la principal. Cada una puede tener su modelo; los demás ajustes son los de siempre. Cuando una agota su cuota, la sesión sigue con la siguiente y muestra cuál está usando; recuerda los últimos turnos y lo oído hace poco, no la reunión entera. Puedes guardar hasta 5 claves.

Dos claves del mismo proyecto de Google comparten cuota. Las condiciones de Google piden no eludir sus límites: sumar cuentas puede considerarse eso y Google podría suspenderlas.

### Empezar una sesión

1. Abre **Comenzar**.
2. Elige **Perfil** e **Idioma de la reunión**.
3. Pulsa **Probar audio** y reproduce algo para comprobar que se oye.
4. Pulsa **Siguiente**.
5. Si quieres, escribe en **Instrucciones personalizadas** y agrega archivos PDF, Word, Excel, PowerPoint o de texto (TXT, MD, CSV). La app los convierte a Markdown en tu equipo, con sus títulos y tablas, antes de enviarlos a la IA. De un documento escaneado o de sus imágenes no lee nada. Los comentarios de revisión y el texto borrado no se envían; las notas del orador y las filas o columnas ocultas de una hoja, sí.
6. Pulsa **Empezar**.

Al terminar, la ventana se reduce y muestra que está escuchando.

### Pedir ayuda durante la sesión

1. Elige **Responder**, **Resumir**, **Explicar**, **Acortar** o **Preguntas**.
2. O escribe en **Escribe un mensaje...** y envíalo.
3. Pulsa el botón de la cámara para incluir lo que hay en pantalla.

Al terminar, la respuesta aparece en la ventana y puedes copiarla.

### Usar el micrófono

De fábrica, la app solo oye lo que suena en el equipo. Si activas el micrófono, la IA sabe también qué dijiste tú. No te contesta a ti: lo usa para responder a la otra persona.

1. Ponte audífonos. Con altavoces, la app descarta la voz de la otra persona, pero puede perder lo que digas a la vez.
2. Abre **Configuración** y, en **Micrófono**, activa **Escuchar también mi micrófono**.
3. Lee el aviso y pulsa **Activar micrófono**.
4. Empieza una sesión.

Al terminar, la ventana muestra **Micro abierto**. Púlsalo, o usa `Ctrl` + `Alt` + `M`, para apagarlo y encenderlo. En pausa no se envía nada, y al terminar la sesión el micrófono se cierra, también si termina sola por falta de cuota o de conexión.

Lo que dices se envía a Google para pasarlo a texto y queda en el historial como **Tú**; el audio no se guarda. Al terminar, el resumen también lo tiene en cuenta. También se oye a quien esté cerca de ti.

Con el plan gratuito, la transcripción tiene su propio límite, aparte del de la sesión. Mientras hablas hay dos conexiones abiertas con Google; si usas la misma clave en otros programas, cuentan juntas.

### Practicar antes de la reunión

La IA hace de la otra persona y habla con voz; tú contestas por el micrófono, como en una videollamada. Los dos retratos y sus nombres son ficticios.

1. Abre **Comenzar** y elige **Perfil** e **Idioma de la reunión**.
2. Pulsa **Siguiente**. Si quieres, escribe tus instrucciones y agrega tus archivos: las preguntas saldrán de ahí. Después, pulsa **Practicar**.
3. Elige con quién: **Laura** o **Daniel**. La app lo recuerda.
4. La primera vez, lee qué se abre y qué se envía, y pulsa **Aceptar y empezar**. Después, **Empezar práctica**.
5. Contesta en voz alta. Puedes hablar encima: se calla y te escucha.
6. Pulsa **Colgar** cuando quieras, también a mitad.

| Perfil | La IA hace de |
|---|---|
| Entrevista | Quien te entrevista |
| Ventas | Un cliente |
| Reunión | Un colega |
| Presentación | El público que pregunta |
| Negociación | La otra parte |
| Examen | Quien te examina |
| Uno tuyo | La otra persona de la situación que describiste |

Ponte audífonos: con altavoces, la app quita la voz de la IA de tu micrófono, pero puede perder lo que digas a la vez. Si te corta mientras piensas, sube **Espera antes de responder** en **Configuración**.

Al colgar, la práctica queda en **Historial** como **Práctica**, con un repaso: qué fue bien y qué mejorar. El repaso gasta una petición de tu cuota y se desactiva igual que [el resumen](#ver-el-resumen-de-una-sesión). La práctica gasta la misma cuota que una sesión.

Tu voz, tus instrucciones y tus archivos se envían a Google; con el plan gratuito puede usarlos para mejorar sus productos. No pongas ahí lo que no quieras compartir.

### Ver el resumen de una sesión

Al terminar una sesión en la que se habló, la app escribe un título, un resumen, las decisiones, las tareas y un borrador de mensaje para los demás. Suele tardar segundos, o varios minutos si Google está saturado; puedes seguir usando la app.

1. Abre **Historial** y pulsa la sesión.
2. Abre la pestaña **Resumen**.
3. Para enviar el mensaje, pulsa **Copiar borrador**, pégalo donde quieras y completa lo que esté entre corchetes.

Revísalo antes de usarlo: la IA puede equivocarse. Solo sabe lo que dijiste tú si tenías [el micrófono activado](#usar-el-micrófono); entonces, lo que te comprometiste a hacer aparece en las tareas como tuyo.

Si una sesión no lo tiene, pulsa **Crear resumen**. Cada uno envía a Google lo que se oyó, lo que dijiste por el micrófono y lo que escribiste o pediste en la sesión, sin las respuestas de la IA, y gasta una petición de tu cuota. Para que no se pida solo, desactiva **Resumen al terminar la sesión** en **Configuración**.

El historial conserva, cifrado, todo lo que se oyó en cada sesión y lo que dijiste por el micrófono, también lo que no tuvo respuesta y aunque desactives el resumen. Para quitarlo, borra el turno o la sesión en **Historial**.

### Buscar en el historial

1. Abre **Historial**.
2. Escribe en **Buscar sesiones...** algo que se dijo, que dijiste tú, que respondió la app, que se vio en pantalla o que está en el resumen. No hacen falta mayúsculas ni acentos.
3. Pulsa la sesión para abrirla.

Al terminar, ves la conversación. Al volver, tu búsqueda sigue ahí.

### Guardar una sesión en un archivo

1. Abre **Historial**.
2. En la fila de la sesión, pulsa el botón del disquete, **Guardar en un archivo**.
3. Elige la carpeta y, si quieres, cambia el nombre. Pulsa **Guardar**.

Al terminar, tienes un archivo `.md` con el mismo texto que al copiar la conversación, incluido el resumen. Se abre con el Bloc de notas o con cualquier editor.

Ese archivo **no está cifrado**: puede leerlo cualquiera que llegue a él. Queda fuera de la app, así que **Borrar todos los datos** no lo borra; si ya no lo quieres, bórralo tú.

### Crear un perfil propio

1. Abre **Perfiles**.
2. Pulsa **Nuevo perfil**.
3. Escribe el **Nombre** y las **Instrucciones**.
4. Pulsa **Guardar**.

Al terminar, el perfil aparece en **Mis perfiles** y en **Comenzar**.

### Descargar una versión nueva

Cuando hay una versión más reciente, el menú lateral muestra **Versión … disponible**.

1. Pulsa **Descargar**: se abre su página en el navegador.
2. Sigue los pasos de [Actualizar](../README.md#actualizar).

Con **Descartar**, el aviso no vuelve a salir hasta la siguiente versión. Para que la app no lo compruebe, desactiva **Avisar de versiones nuevas** en **Configuración**.

### Borrar tus datos

1. Abre **Configuración**.
2. Pulsa **Borrar todos los datos**.
3. Confirma.

Al terminar, se borran las claves, los perfiles, los adjuntos y el historial. No se puede deshacer. Los archivos en los que guardaste una sesión siguen donde los dejaste.

## Problemas frecuentes

| Aviso | Causa | Solución |
|---|---|---|
| Windows protegió su PC | El ejecutable no está firmado y SmartScreen no lo reconoce. | Comprueba el archivo y decide si abrirlo con los pasos de [Aviso de Windows](../README.md#aviso-de-windows). No desactives la protección. |
| Se agotó la cuota de Gemini. Prueba más tarde o elige otro modelo. | Llegaste al límite de todas tus claves. | Espera, elige otro modelo o agrega la clave de otra cuenta en **Conexión**. |
| Se perdió la conexión. Vuelve a empezar la sesión. | La sesión en vivo se cortó. | Revisa tu internet y empieza otra sesión. |
| No se pudo abrir la salida de audio. Revisa que los altavoces o audífonos estén conectados y libres. | Windows no tiene salida de audio o la usa otro programa. | Conecta un dispositivo, cierra el programa que lo use y prueba otra vez. |
| No se pudo guardar. No tienes permiso en esa carpeta. Elige otra. | Windows no te deja escribir en esa carpeta. | Guarda la sesión en otra, como Documentos. |
| No se pudo reemplazar el archivo. Cierra el programa que lo usa o elige otro nombre. | Otro programa tiene abierto el archivo que ibas a reemplazar, que sigue como estaba. | Cierra ese programa o guarda con otro nombre. |
| No se pudo resumir la sesión | Faltó cuota, conexión o un modelo; el aviso dice cuál. | La sesión está completa. Abre su pestaña **Resumen** y pulsa **Volver a intentar**. |
| Windows bloquea el micrófono. | El permiso de Windows está apagado. | En la Configuración de Windows, en **Privacidad** (en Windows 11, **Privacidad y seguridad**) > **Micrófono**, activa el acceso y también el de las aplicaciones de escritorio. |
| No hay ningún micrófono disponible. | No hay ninguno conectado o lo usa otro programa en exclusiva. | Conéctalo o cierra ese programa: la app lo usa en cuanto puede, sin reiniciar la sesión. |
| Tu clave no tiene un modelo que transcriba el micrófono. | Google no ofrece ese modelo a tu clave. | La sesión funciona sin micrófono. Pulsa **Probar conexión** o usa otra clave. |
| La IA de la práctica dice que no me escuchó. | Hablaste muy bajo o muy corto, o a la vez que ella con altavoces. | Repítelo más cerca del micrófono o usa audífonos. |
| Lo que digo no aparece en el historial. | Hablas bajo, o a la vez que la otra persona con altavoces. | Acércate al micrófono o usa audífonos. |
| Suena muy bajo para captarlo. Sube el volumen. | El volumen del equipo es bajo. | Súbelo y pulsa **Probar audio**. |
| Tu clave no tiene ninguna opción que funcione con esta app. | La clave no da acceso a un modelo compatible. | Crea otra clave en Google AI Studio. |
| Otra app ya usa algunos atajos | Dos aplicaciones usan la misma combinación. | Cambia el atajo en **Atajos**. |

## Ayuda

Para reportar un fallo, abre un [issue](https://github.com/williamslml/copiar-meeting-assistant/issues).
