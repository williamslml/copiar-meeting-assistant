# Seguridad

Las reglas de seguridad de este proyecto.

## Secretos

- Nunca en el código ni en el repositorio. La clave de Gemini la escribe cada persona en la aplicación.
- Un secreto que llegó a un commit se da por expuesto y se cambia.

## Entradas

- PDF y documentos de Office: se convierten en un proceso aparte, con 30 segundos y 1 GiB de memoria como máximo. Se envían también las notas del orador y las filas o columnas ocultas de una hoja; los comentarios y lo borrado con control de cambios, no.
- Adjuntos: 30 MB por archivo como máximo, y se envían los primeros 60 000 caracteres (`src/attachments/`).
- Perfiles: se validan con `profiles::validate`.
- Resumen que devuelve la IA: se corta al leerlo a 80 caracteres de título, 6000 de texto, 6000 de borrador y 50 decisiones y 50 tareas de 500 caracteres cada una (`src/summary.rs`).

## Acceso

- No hay cuentas. El acceso a Gemini usa la clave propia de cada persona.

## Dependencias

Cómo se eligen y se actualizan, con las de seguridad primero: [dependencies.md](dependencies.md).

## Datos

- Las claves, el contexto, los perfiles, los adjuntos y el historial se guardan cifrados con DPAPI en `%APPDATA%\copiar-config`.
- El historial conserva todo lo que se oyó en cada sesión, es decir, lo que dijeron los demás, con respuesta o sin ella, y lo que dijo la persona si activó el micrófono. No depende de que el resumen ni las respuestas automáticas estén activados.
- Una sesión exportada desde el historial es un archivo `.md` **sin cifrar**, en la carpeta que elige la persona y fuera de la de la app. "Borrar todos los datos" y el borrado de emergencia no lo borran.
- El audio y las capturas se envían a Google solo durante una sesión activa.
- El micrófono está apagado de fábrica. Solo se abre si la persona lo activó tras leer el aviso, durante una sesión, y se ve en todo momento que está abierto. Al apagarlo o al terminar la sesión por cualquier motivo se suelta el dispositivo, también mientras se escribe el resumen; en pausa no se envía nada.
- Una [práctica](../specs/modo-practica/spec.md) abre el micrófono aunque el ajuste esté apagado: la persona lee antes qué se abre y qué se envía, y sin aceptarlo no empieza. Se envían a Google su voz, el perfil, sus instrucciones y sus adjuntos, y con el plan gratuito Google puede usarlos para mejorar sus productos. El micrófono se suelta al silenciarlo, al colgar y si la práctica termina sola. Los nombres y las caras con los que se practica son ficticios; el nombre que escribe la persona para sus iniciales no sale del equipo.
- La voz de la IA solo suena: no se guarda, y su eco se quita del micrófono.
- Del micrófono se envía a Google solo cuando se habla, sin el eco de los altavoces, para pasarlo a texto. El audio no se guarda ni se registra; el texto queda en el historial, cifrado.
- Lo que se dijo en una sesión (lo oído, lo que dijo la persona por el micrófono y lo que escribió o pidió con un botón) se envía otra vez a Google, como texto y sin las respuestas de la IA, para resumirla: al terminarla, si *Configuración → Respuestas → Resumen al terminar la sesión* está activado, o al pulsar **Crear resumen**. Nunca al salir de la app ni tras borrar los datos.
- Lo oído es contenido de otras personas: va a la IA delimitado como datos, con la orden de no obedecerlo, y el resumen solo se muestra y se guarda; la app no ejecuta nada de lo que diga. En una práctica, lo que escribió la persona y sus adjuntos van delimitados igual, y lo que dice no puede sacar a la IA de su papel. Lo que dijo la persona lleva la marca `[User said]`, que nada de lo oído puede imitar: en todo texto de los demás que se le envía a la IA, los corchetes se cambian por paréntesis (`heard::from_others`).
- Al abrirse, la app pregunta a GitHub cuál es la última versión publicada (`src/updates.rs`). No envía ningún dato de la persona ni la versión instalada; GitHub ve la dirección IP, como en cualquier conexión. Se desactiva en *Configuración → Privacidad y datos*, y no ocurre antes de pasar la bienvenida.
- De esa respuesta solo se usa el número de versión: ni se descarga nada ni se abre una dirección que venga en ella. Se lee como mucho 1 MB y durante 5 segundos; pasado cualquiera de los dos, se abandona.
- Se protege de otro usuario y de la copia a otro equipo, no de un programa que se ejecute con el mismo usuario.
