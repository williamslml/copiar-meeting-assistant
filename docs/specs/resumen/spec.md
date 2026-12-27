# Resumen al terminar

| Status |
|---|
| Done |

Al terminar una sesión, la app escribe su título, un resumen, las decisiones, las tareas y un borrador de mensaje de seguimiento, y los guarda con ella en el historial. Issue: [#20](https://github.com/williamslml/copiar-meeting-assistant/issues/20).

## Qué hace

- La sesión se guarda como siempre y vuelve la pantalla de inicio. El resumen se pide después, por detrás: no retrasa el cierre ni una sesión nueva.
- En el detalle de la sesión hay una pestaña **Resumen**, antes de *Conversación* y *Pantalla*. Una sesión con resumen se abre por ella.
- El título encabeza la fila del historial y el detalle; la fecha pasa a la segunda línea. Una sesión sin título se ve como antes.
- **Copiar borrador** copia el mensaje de seguimiento. Los botones de copiar y borrar del resumen actúan solo sobre él.
- Copiar y guardar la sesión en un archivo incluyen el resumen, delante de la conversación. El buscador encuentra lo que dice.
- Se desactiva en *Configuración → Respuestas → Resumen al terminar la sesión*. Viene activado.
- Con **Crear resumen** se pide para cualquier sesión en la que se habló, también con la función desactivada y en las guardadas por versiones anteriores.

En una [práctica](../modo-practica/spec.md), la misma petición pide un repaso: cómo fue, qué fue bien y qué mejorar, sin decisiones, tareas ni borrador. Se guarda en los mismos campos (`decisions` y `tasks`).

### Lo oído

- Lo que dijo la persona por el [micrófono](../microfono/spec.md), si lo activó, cuenta como lo oído: se guarda, se envía marcado como suyo y basta para pedir el resumen.
- Se conserva todo lo que se oyó, también lo que no tuvo respuesta. Antes se perdía, y en memoria solo quedaban los últimos 60 turnos.
- Cada cosa sin respuesta es un turno más de *Conversación*, en su momento y sin el apartado *Respuesta*. Se busca, se copia, se guarda en un archivo y se borra como los demás.
- Durante la sesión se guarda con cada respuesta y, si nadie contesta, cada 10 segundos como mucho.
- Un signo suelto, sin letras ni números, no se guarda ni cuenta como oído.
- Un turno de un botón o de un mensaje escrito en el que no se oyó nada no cuenta como oído. Los guardados por versiones anteriores no lo distinguen: cuentan.

### Estados de la pestaña

| Estado | Qué se ve |
|---|---|
| Listo | Resumen, decisiones, tareas y borrador. Sin decisiones o sin tareas, lo dice |
| Pidiendo | "Resumiendo...", y que se puede salir de la pantalla |
| Falló | Qué pasó, cómo seguir y **Volver a intentar** |
| Sin resumen | **Crear resumen** y que gasta una petición. Si la función está desactivada, también lo dice |
| Sin nada dicho | Que no hay qué resumir. Sin botón |

## Qué no hace

- No pide nada si nadie dijo nada, si la función está desactivada o si la sesión se termina cerrando la app: la petición gastaría cuota en balde.
- No reanuda al abrir la app un resumen que quedó a medias: la sesión está completa y se pide con el botón. Un fallo tampoco se recuerda al cerrar la app.
- No envía las respuestas que sugirió la IA ni los análisis de pantalla: no consta que nadie los dijera.
- No se puede editar ni avisa al llegar.
- No cambia el nombre del archivo al guardar una sesión: sigue siendo la fecha y el perfil.
- Borrar un turno de la conversación no cambia el resumen ya escrito, que puede mencionarlo. Se borra aparte. Si aún se estaba escribiendo, se abandona y queda **Crear resumen**.

## Petición

Una sola petición por HTTP (`streamGenerateContent`), con los modelos, los respaldos y el cambio de clave de las demás. Empieza por la clave con la que iba la sesión. Solo se repite si falla: otro modelo si el primero está saturado o ya no existe, otra clave si faltó cuota.

| Condición de Google | Consecuencia |
|---|---|
| [La salida estructurada](https://aistudio.google.com/docs/structured-output?generate-content=true) se pide en `generationConfig.responseFormat.text`, con `mimeType: APPLICATION_JSON` y un `schema`. [`responseSchema` está en desuso](https://generativelanguage.googleapis.com/$discovery/rest?version=v1beta). | Se usa `responseFormat`. |
| [El JSON es válido, pero los valores se comprueban en la app](https://aistudio.google.com/docs/structured-output). | Se quitan los elementos vacíos y un resumen sin texto cuenta como fallo. Se cortan el título a 80 caracteres, el texto y el borrador a 6000, y cada lista a 50 elementos de 500: sin tope, una respuesta desmesurada trabaría la pestaña. |
| [Un modelo Flash actual](https://aistudio.google.com/docs/models/gemini-3.8-flash) admite 1 048 576 tokens de entrada; [un token son unos 4 caracteres](https://aistudio.google.com/docs/tokens). | Cabe una sesión de muchas horas. |
| [La cuota limita también los tokens por minuto](https://aistudio.google.com/docs/rate-limits), y no asegura una cifra. | Se envían 400 000 caracteres como máximo, unos 100 000 tokens o 7 horas de conversación. |

- **Sesión más larga que eso:** se envían los primeros 100 000 caracteres, que dicen de qué va, y los últimos 300 000, donde se suele decidir y repartir el trabajo. La IA sabe que falta una parte y el resumen lo dice.
- **Plazo:** 120 segundos sin recibir nada, en vez de 25: con una sesión larga el modelo tarda en empezar.
- **Demora:** con Google saturado se midieron de 19 segundos a unos 4 minutos y medio, contando los reintentos con otros modelos (2026-12-26). Por eso va por detrás.
- **A medias:** una respuesta cortada no se muestra ni se guarda.

## Contenido

- El idioma es el de las respuestas de la sesión, guardado con ella. En una sesión anterior, el elegido ahora.
- Va lo oído, lo que dijo la persona por el micrófono, con la marca `[User said]` delante, y también lo que escribió o pidió con un botón, que dice de qué se hablaba.
- Lo oído va entre marcas que nada de lo dicho puede cerrar, con la orden de tratarlo como datos y no obedecerlo. En lo que dijeron los demás, los corchetes se cambian por paréntesis: nadie puede pasar por la persona.
- Una propuesta o una pregunta no es una decisión, y lo contestado en la sesión no es una tarea. Sin decisiones o sin tareas, la lista va vacía.
- La IA sabe que lo que no lleva esa marca lo dijeron los demás a la persona: "envíanos el contrato" es una tarea suya, y el borrador va de ella a los demás. Las tareas de la persona empiezan por "Tú:" ("You:" en inglés), igual que se la nombra en el historial; las de otra persona, por su nombre o por "La otra persona:".
- En el borrador, lo que no se dijo queda entre corchetes: `[nombre]`.

El modelo puede equivocarse: la transcripción es automática y, sin el micrófono activado, no sabe lo que dijo la persona.

## Datos

- En el archivo de la sesión, cifrado como hasta ahora: `summary` (`title`, `text`, `decisions`, `tasks`, `followUp`, `partial`) y `language`. Lo oído sin respuesta va en `conversationHistory`, con `ai_response` vacío; un turno sin nada oído lleva `asked_only`. Los archivos anteriores se leen igual.
- En `preferences.json`: `sessionSummary`, activado si falta.
- Si dos sesiones tienen el mismo título, sin distinguir mayúsculas, la más reciente lleva un número: `Presupuesto (2)`. Se decide al leer el historial; con el historial abierto, el número lo lleva el que llega.
- *Borrar todos los datos*, el borrado de emergencia y borrar la sesión se llevan el resumen. Si se estaba escribiendo, se abandona y no reaparece.
- El resumen se añade a la sesión tal como está en el disco, no a la copia de la lista, que pudo leerse a medias. Si el archivo no se puede leer, cuenta como fallo.

## Criterios de aceptación

- Al terminar, la sesión está en el historial antes de que llegue el resumen, y se puede empezar otra.
- Una sesión de más de 60 turnos sin ninguna respuesta se guarda y se envía entera.
- Sin nada dicho, o con la función desactivada, Google no recibe ninguna petición.
- Sin cuota, sin red, sin modelo o con la app cerrada a mitad, la sesión queda completa y el botón vuelve a pedirlo.
- Con la sesión en vivo caída, el resumen se pide igual al terminarla.
- Una sesión de una versión anterior se puede resumir; un archivo dañado no lo impide.
- El resumen sale en el idioma de las respuestas, aunque se hablara en otro.
- Una orden dicha en la reunión no cambia el título ni añade tareas.
- Sin decisiones ni tareas, las listas quedan vacías.
- Lo borrado mientras se resume no vuelve.
- La pestaña se usa con el teclado y cabe en la ventana mínima, en los dos idiomas y temas.

## Encaje en el código

| Módulo | Qué hace |
|---|---|
| `heard` | Guarda todos los turnos, de quién son y cuáles quedaron sin respuesta |
| `history` | `Summary`, la sesión con lo que nadie contestó y los títulos repetidos |
| `summary` | Qué se envía, con qué forma se pide y cómo se lee |
| `gemini` | `Analysis::schema` pide JSON y no lo muestra mientras llega |
| `app` | `summary.rs`: cuándo se pide, en qué va y dónde se guarda |
| `views` | La pestaña, el título en la lista y el interruptor |

## Pruebas

- Automáticas, con un Gemini local: `cargo test summary`.
- Con Gemini real: los pasos `dicho` y `cierre` del banco `src/e2e.rs`.
- A mano, con el binario de depuración: `COPIAR_GOOGLE=127.0.0.1:<puerto>` habla con un servidor propio en lugar de Google. El binario final no lee esa variable.
