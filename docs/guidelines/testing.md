# Pruebas

Qué se prueba en este proyecto y cómo.

## Qué se prueba

- Flujos y pantallas: la app entera sin ventana, bandeja ni atajos, contra un Gemini local (`src/tests/`).
- Lógica: turnos, visión, datos, cifrado, instrucciones, atajos y cliente de Gemini contra un servidor local.
- Las pruebas marcadas con `#[ignore]` necesitan equipo o servicios reales y no corren en la CI.

## Tipos

| Tipo | Carpeta | Herramienta |
|---|---|---|
| Unitarias | En cada archivo de `src/` (`mod tests`) | `cargo test` |
| De la app entera | `src/tests/`: la app es un solo ejecutable, sin biblioteca que probar desde `tests/` | `cargo test tests::flows` y `cargo test tests::screens` |
| De extremo a extremo, a mano | `src/e2e.rs` | `cargo test -- --ignored`, con `COPIAR_E2E` y una clave real |

## Reglas

- Cada cambio lleva su prueba, y cada error corregido una prueba que lo reproduce.
- Una prueba por comportamiento, con un nombre que lo describa.
- Sin red real ni servicios externos en las unitarias.
- Los archivos temporales y los datos de la app salen de `src/testing.rs`: se borran solos y una prueba nunca toca los datos reales.
- Una prueba nunca escucha el audio, captura la pantalla ni llama a Google: usa `System::fake`.
- Para cambiar pantallas sin cambiar su aspecto, ejecuta `cargo test every_screen` con `COPIAR_SHAPES=<carpeta>` antes y después, y compara las dos carpetas.
- El banco de `src/e2e.rs` lee la clave y el modelo guardados por la app, sin escribir nada. Los pasos `corte` y `sin_cuota` cortan de verdad la conexión con Gemini para probar qué pasa al reconectar. `microfono` dice un WAV por el micrófono, con otro sonando a la vez (`sounding`) y su eco (`echo`) si se quiere. `dicho` añade turnos oídos desde un archivo de texto (los que empiezan por `[User said]: `, de la persona) y `cierre` pide el resumen, con otro modelo si se indica en `COPIAR_E2E_SUMMARY_MODEL`.
- En una práctica (`practice` en el caso), `practica` dice un WAV por el micrófono y espera la respuesta, o calla; `encima` habla mientras suena la IA y `cuelga` termina a mitad. `echo` es lo que vuelve por los altavoces. La voz de la IA queda en `voz-<caso>.wav` y lo que entró por el micrófono, en `micro-<caso>.wav`: con los dos se repite el filtro de eco sin conexión. `lag` retrasa esos segundos todo lo que manda Gemini.
- Cada paso de una práctica deja en el resultado `sound` y `wire`. `sound` lleva los bloques que llegaron a Gemini mientras sonaba la IA y sin nadie hablando (`leaks`, con hora, nivel, parecido, retraso conocido y hueco entre bloques), los que tenían voz y se perdieron, y el mayor hueco. `wire` lleva, con su hora, los avisos de la app y lo que contestó Gemini, también `interrupted`.
- El banco da cada bloque con su hora, como Windows, aunque se atrase. Lo que no imita es el audio que Windows tira cuando la app se atasca.
- Con `COPIAR_E2E_RELAY=<puerto>`, el banco atiende a la app abierta con `COPIAR_GOOGLE=127.0.0.1:<puerto>` y una clave cualquiera: él pone la guardada. Lo que oye el micrófono de verdad no pasa de ahí; en su lugar dice el `di.wav` que se deje en la carpeta, y con un archivo `corta` se cae la llamada.
- Las pruebas con el micrófono real cuentan niveles y bloques, nunca guardan audio. Las voces son sintéticas.
- Comando: `cargo test`.
