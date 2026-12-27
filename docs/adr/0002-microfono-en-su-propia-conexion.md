# 0002. El micrófono, en su propia conexión que solo transcribe

| Status | Date |
|---|---|
| Accepted | 2026-12-26 |

## Contexto

La sesión en vivo responde sola cuando alguien termina de hablar. Si oyera también a quien usa la app, le contestaría a esa persona.

La documentación de Gemini Live, consultada el 2026-12-26, dice:

- La detección de voz [cierra el turno y pide respuesta](https://ai.google.dev/gemini-api/docs/live-guide) con la voz del audio que recibe. No documenta cómo separar a varias personas ni cómo enviar dos sonidos distintos por una conexión.
- Un mensaje `clientContent` con `turnComplete: false` [se añade a la conversación sin generar respuesta, y uno que llega durante una respuesta la corta](https://ai.google.dev/api/live).
- [`gemini-transcribe-live-1`](https://ai.google.dev/gemini-api/docs/live-api/live-transcribe) solo devuelve el texto de lo que oye. Tiene plan gratuito y [límites propios](https://ai.google.dev/gemini-api/docs/rate-limits).

## Decisión

El micrófono va por una segunda conexión, con un modelo que solo transcribe. Cada frase se añade a la conversación principal como texto etiquetado, con el turno abierto, cuando no hay nadie hablando ni una respuesta a medias.

## Alternativas

- Mezclar los dos sonidos en un flujo, con marcas de quién habla: la detección de voz contestaría a la persona, y con dos voces a la vez no hay marca que las separe.
- Detección de voz manual en la conexión principal: habría que decidir en la app cuándo acaba cada turno, también el de la otra persona, que hoy funciona bien.
- Una segunda conexión con un modelo que conversa, sin mostrar lo que diga: gasta cuota en respuestas que nadie lee.
- Transcribir en el equipo: exige una dependencia grande y descargar un modelo.

## Consecuencias

- Quien transcribe no puede contestar: que la IA no responda a la persona no depende solo de pedírselo.
- Hay hasta dos conexiones a la vez y dos cuotas. Si falla la del micrófono, la sesión no se entera.
- Lo que dice la persona llega uno o dos segundos después, y nunca a mitad de una respuesta.
- Una clave sin modelo de transcripción no puede usar el micrófono.
- Los modelos 2.x olvidan el turno abierto: para ellos se cierra y lo que contesten no se muestra.
- El eco hay que quitarlo en la app, comparando con el audio del sistema (`src/audio/echo.rs`).
