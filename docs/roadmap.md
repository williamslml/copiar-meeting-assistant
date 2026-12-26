# Roadmap

Hacia dónde va el proyecto, por orden de prioridad y sin fechas. Cada elemento sale de un issue y lo enlaza. Lo terminado sale de aquí y aparece en el CHANGELOG.

## Visión

Un copiloto de IA para Windows que sigue la conversación en tiempo real y ayuda a responder con claridad, con la clave de cada persona y sin servidor propio.

## Now

<!-- En qué se trabaja ahora, con el enlace a su issue y, si la tiene, a su especificación en docs/specs/. -->
- **Ejecutable descargable:** cada versión publicada trae el `.exe`, y el README explica cómo instalarlo sin compilar y qué resuelve la app (prueba de modelos en vivo y cambio de clave al agotarse la cuota). Issue: [#14](https://github.com/williamslml/copiar-meeting-assistant/issues/14).
- **Micrófono opcional:** apagado por defecto, para que la IA sepa también qué dijiste tú. Cambia la promesa de no abrir el micrófono: actualiza la guía de uso y `guidelines/security.md`. Issue: [#15](https://github.com/williamslml/copiar-meeting-assistant/issues/15).
- **Aviso de versión nueva:** la app avisa cuando hay una versión más reciente. Issue: [#16](https://github.com/williamslml/copiar-meeting-assistant/issues/16).
- **Etiqueta al reconectar:** el contexto se reenvía como "[Interviewer]" en cualquier perfil; debe corresponder al perfil de la sesión. Issue: [#17](https://github.com/williamslml/copiar-meeting-assistant/issues/17).
- **Buscar en el contenido:** el buscador del historial encuentra también lo que se habló, no solo la fecha y el perfil. Issue: [#18](https://github.com/williamslml/copiar-meeting-assistant/issues/18).
- **Exportar la sesión:** guardar una sesión del historial en un archivo `.md`. Issue: [#19](https://github.com/williamslml/copiar-meeting-assistant/issues/19).
- **Cierre de sesión:** al terminar, resumen, decisiones, tareas y borrador de seguimiento, en una pestaña nueva del historial y con título para la sesión. Issue: [#20](https://github.com/williamslml/copiar-meeting-assistant/issues/20).
- **Modo práctica:** la IA hace de entrevistador o de cliente antes de la reunión real. Issue: [#21](https://github.com/williamslml/copiar-meeting-assistant/issues/21).

## Next

<!-- Lo siguiente, ya decidido, cada uno con el enlace a su issue. -->
Por definir.

## Later

<!-- Lo que se quiere hacer más adelante, sin compromiso, cada uno con el enlace a su issue. -->
Por definir.

## Descartado

<!-- Lo que se decidió no hacer, y por qué; su issue se cierra con el mismo motivo. -->
- **Linux:** la app usa funciones de Windows para el audio, la ventana y el cifrado; cambia el alcance del proyecto. Issue: [#22](https://github.com/williamslml/copiar-meeting-assistant/issues/22).
- **Otros proveedores de IA:** la sesión en vivo depende de Gemini Live; cambia el alcance del proyecto. Issue: [#23](https://github.com/williamslml/copiar-meeting-assistant/issues/23).
