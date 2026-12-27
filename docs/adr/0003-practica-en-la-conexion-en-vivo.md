# 0003. La práctica usa la misma conexión en vivo, con voz de ida y vuelta

| Status | Date |
|---|---|
| Accepted | 2026-12-26 |

## Contexto

En una práctica la IA habla con voz y oye a la persona por el micrófono. En una reunión hace lo contrario: oye el equipo, escribe y nunca contesta a la persona. La conexión con Gemini Live, la reconexión, el cambio de clave y los errores son los mismos en los dos casos.

## Decisión

La práctica es la sesión en vivo de siempre con una voz (`SessionParams::voice`). El micrófono va directo a ella y la voz de Gemini pasa a una cola, `audio::Speech`, que comparten la conexión, la salida de audio y la pantalla. Lo que cambia en la conexión está en `gemini/connection/rehearsal.rs`.

## Alternativas

- Una segunda clase de sesión solo para practicar: duplicaría la reconexión, el cambio de clave y los errores.
- Enviar la voz a la pantalla con los eventos y que ella la haga sonar: con la ventana minimizada u ocupada, se cortaría.
- Texto con Gemini y voz de Windows: no suena natural y no se le puede interrumpir.
- El micrófono por su propia conexión, como en una reunión ([ADR 0002](0002-microfono-en-su-propia-conexion.md)): la IA tiene que oír a la persona para contestarle.

## Consecuencias

- Una mejora en la conexión sirve para los dos modos.
- `gemini` depende de `audio`, para la cola de la voz.
- La cola sabe qué muestra se oye en cada momento: de ahí salen los labios, los subtítulos y qué parte de una frase cortada llegó a decirse.
- El micrófono reutiliza el filtro de eco: también en una práctica hay que escuchar lo que suena en el equipo, sin enviarlo.
