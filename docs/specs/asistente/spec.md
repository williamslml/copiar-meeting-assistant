# Asistente de reuniones

| Status |
|---|
| Done |

Cómo se comporta la aplicación hoy.

## Conexión

- **Varias claves:** hasta 5, una por cuenta, con cambio automático al agotarse la cuota. Ver [varias claves](../claves-multiples/spec.md).
- **Modelos:** tras probar la conexión, la app prueba cada modelo en vivo con la misma conexión de una sesión (instrucción, razonamiento, imagen y audio hablado) y recomienda el que oye, acierta más y responde antes. Solo se prueban los modelos nuevos; los resultados se guardan en `model-tests.json`. Cada prueba consume peticiones de tu cuota.
- **Ahorrar cuota** (activado por defecto, en *Configuración → Respuestas*): la memoria de la conversación se recorta al llegar a unos 16.000 tokens, las instrucciones van sin ejemplos, al reconectar se reenvían 6 turnos y en modo *Auto* la pantalla solo se vuelve a enviar cuando se habla de ella. Cada conexión nueva (al reconectar o cambiar de clave) recibe la pantalla una vez, como al empezar, salvo en *Nunca* o en pausa.
- **Memoria al reconectar:** a la conexión nueva (tras un corte o un cambio de clave) se le reenvían los últimos turnos diciendo quién habló: la otra persona con el nombre que le da el perfil (`Interviewer` en Entrevista, `Prospect` en Ventas, `Participant` en Reunión, `Audience` en Presentación, `Other side` en Negociación, `Question` en Examen), `Other person` en un perfil propio, y aparte lo que pediste con un botón o un mensaje (`User request`) y lo que dijiste por el micrófono (`User said`). El nombre se fija al empezar la sesión: borrar el perfil a mitad no lo cambia.
- **Tono Humano:** además de sonar natural, escribe operaciones y símbolos como se dicen en voz alta.
- **Perfiles:** además de los incluidos puedes crear los tuyos (nombre e instrucciones) y elegirlos en *Comenzar*. Se guardan en `profiles.json`.

## Respuestas

Siempre se responde con **lo que se oye**; la pantalla se añade solo cuando ayuda.

| Modo | Qué hace |
|---|---|
| **Auto** (tiempo real) | Responde solo cuando la otra persona termina de hablar. No transmite silencios, espera una pausa configurable y no responde a ruido. Se activa o desactiva con el botón *Auto*. |
| **Escribir** | Responde a tu mensaje con lo oído y, si hace falta, lo que se ve. |
| **Botones rápidos** | *Responder, Resumir, Explicar, Acortar, Preguntas*: un clic, sin escribir. |
| **Capturar** | Mira la pantalla junto con lo oído y responde. |

El botón **Pantalla** (o *Configuración → Respuestas → Contexto de pantalla*) decide cuándo se usa la pantalla:

- **Auto:** un primer fotograma al empezar, otro cuando la pantalla cambia de forma notable (diapositiva, código, documento) y otro cuando lo que se oye hace referencia a algo visible ("mira esto", "como ves en la diapositiva"). En los mensajes y botones rápidos solo se adjunta si hay una referencia visible.
- **Siempre:** fotogramas más frecuentes mientras haya cambios y, como en *Auto*, otro cuando se habla de la pantalla.
- **Nunca:** solo audio. El botón *Capturar* sigue funcionando cuando lo pulsas.

**Micrófono:** opcional y apagado de fábrica. Activado, la IA sabe también qué dijiste tú, sin contestarte. Ver [micrófono](../microfono/spec.md).

Si la sesión en vivo se cae, las peticiones siguen respondiéndose por HTTP con la transcripción reciente (y la captura si hace falta).

## Atajos

Se editan en el menú *Atajos*. Los atajos globales solo están activos durante una sesión, para no quitarle teclas a otras aplicaciones.

| Acción | Atajo por defecto |
|---|---|
| Mover la ventana | `Ctrl` + flechas |
| Mostrar u ocultar | `Ctrl` + `\` |
| Clic a través | `Ctrl` + `M` |
| Encender o apagar el micrófono | `Ctrl` + `Alt` + `M` |
| Analizar pantalla | `Ctrl` + `Enter` |
| Respuesta anterior / siguiente | `Ctrl` + `[` / `]` |
| Desplazar la respuesta | `Ctrl` + `Shift` + `↑` / `↓` |
| Borrado de emergencia | `Ctrl` + `Shift` + `E` |

Un atajo nuevo necesita `Ctrl` o `Alt` (o ser una tecla `F`) y no puede repetir otro. Con *clic a través* activado, un clic en el icono de la bandeja devuelve el control.

## Historial

Las sesiones guardadas se buscan por lo que se habló en ellas y se guardan en un archivo `.md`. Ver [historial](../historial/spec.md).

## Resumen

Al terminar una sesión en la que se habló, la app pide a Google, por detrás, un título, un resumen, las decisiones, las tareas y un borrador de seguimiento, y los guarda en el historial. Gasta una petición de la cuota y se puede desactivar. Ver [resumen al terminar](../resumen/spec.md).

## Práctica

Antes de la reunión, **Practicar** abre una videollamada con la IA en el lugar de la otra persona. Ver [modo práctica](../modo-practica/spec.md).

## Datos

Todo se guarda en `%APPDATA%\copiar-config`: configuración, historial de sesiones, archivos adjuntos y la clave.

La clave, tu contexto, los perfiles, los adjuntos y el historial se guardan **cifrados con tu cuenta de Windows** (DPAPI): no se leen desde otro usuario ni copiando la carpeta a otro equipo, pero sí desde un programa que se ejecute con tu usuario. Si un archivo se daña, se aparta como `.dañado` sin borrarlo.

El audio y las capturas se envían a Google (Gemini) únicamente mientras hay una sesión activa, y el micrófono solo si lo activaste o durante una práctica. Al terminarla, lo que se oyó, lo que dijiste por el micrófono y lo que escribiste o pediste se envía otra vez, como texto, para el resumen, salvo que lo desactives. El historial conserva todo eso, con respuesta o sin ella. En modo *Nunca* no se envía ninguna captura salvo que pulses *Capturar*.

Al abrirse, la app pregunta a GitHub si hay una versión más nueva, sin enviar ningún dato tuyo; se puede desactivar. Ver [aviso de versión nueva](../aviso-de-version/spec.md).

"Borrar todos los datos" en Configuración borra todo lo que hay en esa carpeta y deja solo los ajustes de fábrica. Las sesiones exportadas a un archivo están fuera de ella: no se borran.

## Nombre

Para renombrar la app, cambia `NAME` y `SLUG` en `src/brand.rs`, el campo `name` de `Cargo.toml` y el nombre del ejecutable en `.github/workflows/release-please.yml`.
